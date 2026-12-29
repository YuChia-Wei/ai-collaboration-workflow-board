//! Read and acknowledge the same durable decision. Each presenter supplies
//! the journal scope and an authorized request, never a database connection.
use super::Session;
use crate::{
    OpenError, Operation, collaboration, delivery, replicas,
    source_archive::{self, Archive},
    source_observation::ObservationInput,
    work_records,
};
use board_wire::Fault;
use rusqlite::Transaction;
use serde_json::{Value, json};
use sqlite_support::snapshots::{Result, encode};

pub struct Confirmation<'a> {
    pub scope: String,
    pub payload: String,
    pub received: &'a Value,
}

pub struct Decision<'a> {
    session: &'a Session,
    operation: &'a str,
    confirmation: Option<Confirmation<'a>>,
}

impl Session {
    pub fn decision<'a>(
        &'a self,
        operation: &'a str,
        confirmation: Option<Confirmation<'a>>,
    ) -> Decision<'a> {
        Decision {
            session: self,
            operation,
            confirmation,
        }
    }
}

impl Decision<'_> {
    fn read(
        self,
        lookup: impl FnOnce(&Transaction<'_>) -> Result<Option<Value>>,
    ) -> Result<Option<Value>> {
        let database = &self.session.board.database;
        let checked = |tx: &Transaction<'_>| {
            let saved = lookup(tx)?;
            if saved
                .as_ref()
                .is_some_and(|r| r["operation_id"] != self.operation || !r["accepted"].is_boolean())
            {
                return Err(OpenError::Incomplete);
            }
            Ok(saved)
        };
        let Some(ack) = self.confirmation else {
            return database.read(checked);
        };
        database.write(|tx| {
            Session::remove(tx, &ack.scope, self.operation, &ack.payload)?;
            let saved = checked(tx)?;
            if saved.as_ref() != Some(ack.received) {
                return Err(OpenError::Incomplete);
            }
            Ok(saved)
        })
    }

    pub fn observation(self, op: &Operation<ObservationInput>) -> Result<Option<Value>> {
        let payload = encode(op)?;
        self.read(|tx| {
            Ok(sources_sqlite::source_observation::CATALOG
                .lookup(tx, op.product_id, op.operation_id, Some(&payload))?
                .map(|r| json!(r)))
        })
    }

    pub fn delivery(self, op: &Operation<delivery::Change>) -> Result<Option<Value>> {
        let payload = encode(op)?;
        self.read(|tx| {
            Ok(delivery_sqlite::DELIVERIES
                .lookup(tx, op.product_id, op.operation_id, Some(&payload))?
                .map(|r| json!(r)))
        })
    }

    pub fn collaboration(self, cmd: &collaboration::Command<'_>) -> Result<Option<Value>> {
        cmd.access.require("read")?;
        self.read(|tx| {
            let Some(saved) = collaboration_sqlite::receipt(tx, cmd.id, cmd.operation())? else {
                return Ok(None);
            };
            if saved["request_digest"] != cmd.digest {
                return Err(Fault::conflict("operation_payload_conflict").into());
            }
            if cmd.project
                || saved["operation_id"] != cmd.operation()
                || saved["workflow_ref"] != cmd.request["workflow_ref"]
                || saved["actor"] != cmd.access.actor
            {
                return Err(OpenError::Incomplete);
            }
            Ok(Some(saved))
        })
    }
    pub fn record(self, cmd: &work_records::Command<'_>) -> Result<Option<Value>> {
        self.read(|tx| {
            Ok(records_sqlite::matching_receipt(tx, cmd)?.map(work_records::Record::into_display))
        })
    }
    pub fn restore(
        self,
        access: &work_records::Access,
        archive: &work_records::Record,
    ) -> Result<Option<Value>> {
        let hash = work_records::hash(archive);
        let records = self.session.board.records(access);
        let operation = self.operation;
        self.read(|tx| {
            Ok(records
                .restore_receipt_in(tx, operation, &hash, &archive["manifest"]["cutoff_seq"])?
                .map(work_records::Record::into_display))
        })
    }
    pub fn replica(self, access: &collaboration::Access, body: &Value) -> Result<Option<Value>> {
        replicas::authorize(access, false)?;
        let req = source_archive::Request::parse(body, false)?;
        let source_archive::Operation::Command(cmd) = req.operation else {
            return Err(OpenError::Incomplete);
        };
        let digest = source_archive::request_digest(body, &access.owner, &access.actor);
        self.read(|tx| {
            replicas::on_project(tx, req.project, access, |store| {
                let saved = store.receipt(cmd.id)?;
                if saved.as_ref().is_some_and(|r| {
                    r["project_ref"] != *req.reference
                        || r["request_digest"] != digest
                        || r["command"] != cmd.name
                }) {
                    return Err(OpenError::Incomplete);
                }
                Ok(saved)
            })
        })
    }
}
