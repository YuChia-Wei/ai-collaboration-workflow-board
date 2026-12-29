//! A separate launch can only operate on the one workflow named in an
//! administrator-installed grant. It has no fallback to local-owner access.
mod policy;
#[cfg(test)]
mod tests;

use super::{
    Error, Intent, OpenError, RecordSet, Result, Workspace, intent::finished_without_receipt,
};
use board_composition::{
    collaboration::{self, Access},
    work_records,
};
use chrono::{DateTime, Utc};
use policy::{Binding, Grant, Source};
use serde_json::{Value, json};
use std::path::Path;
use uuid::Uuid;

#[derive(Clone)]
pub struct Participant {
    binding: Binding,
    source: Source,
}

impl Workspace {
    pub fn identity(&self) -> &str {
        self.session.principal()
    }
    pub fn sign_in(&self, credential: &Path) -> Result<Participant> {
        Participant::open(self, Source::Machine, credential)
    }
}

impl Participant {
    fn open(work: &Workspace, source: Source, credential: &Path) -> Result<Self> {
        let binding = source.authenticate(work.identity(), credential)?;
        Ok(Self { binding, source })
    }
    pub fn product(&self) -> Uuid {
        self.binding.product
    }
    pub fn workflow(&self) -> &str {
        &self.binding.workflow
    }
    pub fn subject(&self) -> &str {
        &self.binding.subject_id
    }
    pub fn expires(&self) -> DateTime<Utc> {
        self.binding.expires_at
    }
    pub fn namespace(&self) -> Option<&str> {
        match &self.binding.grant {
            Grant::Approve { namespace } => Some(namespace),
            _ => None,
        }
    }
    pub fn check(&self, work: &Workspace) -> Result<()> {
        self.source.check(&self.binding, work.identity())
    }
    fn scope(&self) -> String {
        let b = &self.binding;
        // The credential and expiry may rotate. A change of subject, binding,
        // target, role or actor kind must never transfer another person's intent.
        let grant = match &b.grant {
            Grant::Execute { kind } => format!("execute/{kind}"),
            Grant::Approve { namespace } => format!("approve/{namespace}"),
        };
        format!(
            "participant/v1/{}/{}/{}/{}/{}/{}",
            b.workspace, b.product, b.workflow, b.binding_id, b.subject_id, grant
        )
    }
    fn task_access(&self) -> Result<Access> {
        let Grant::Execute { kind } = &self.binding.grant else {
            return Err(Error::Access);
        };
        Ok(Access {
            owner: "local-owner".into(),
            actor: json!({"kind":kind,"subject_id":self.subject(),"binding_id":self.binding.binding_id}),
            rights: ["read".into(), "execute".into()].into(),
        })
    }
    pub fn commands(&self) -> Vec<&'static str> {
        self.task_access()
            .map(|a| collaboration::available(&a))
            .unwrap_or_default()
    }
    fn reviewer(&self) -> Result<work_records::Access> {
        Ok(work_records::Access {
            product: self.product(),
            human: false,
            namespace: self.namespace().ok_or(Error::Access)?.into(),
            principal: self.subject().into(),
            roles: vec!["read".into(), "approve".into()],
        })
    }
    pub fn view(&self, work: &Workspace) -> Result<Value> {
        self.check(work)?;
        let board = work.session.board();
        if self.namespace().is_none() {
            return Ok(board.current_review(
                self.product(),
                self.workflow(),
                &self.task_access()?,
            )?);
        }
        Ok(board
            .records(&self.reviewer()?)
            .document_review(self.workflow())?
            .into_display())
    }
    pub fn task_document(&self, work: &Workspace, reference: &Value) -> Result<Value> {
        self.check(work)?;
        let query = json!({"service_contract_version":collaboration::PROFILE,"schema_version":"2.0","query":"document.read",
            "payload":{"workflow_ref":collaboration::reference(self.product(),self.workflow()),"document_ref":reference}});
        Ok(work.session.board().query(&query, &self.task_access()?)?)
    }

    fn authorize(&self, intent: &Intent) -> Result<String> {
        match intent {
            Intent::Collaborate(_) => {
                let access = self.task_access()?;
                let cmd = intent.command(&access)?;
                if cmd.id != self.product() || cmd.workflow() != self.workflow() {
                    return Err(Error::Access);
                }
                Ok(cmd.operation().into())
            }
            Intent::Record {
                product,
                set: RecordSet::Portable(ns),
                body,
            } => {
                let access = self.reviewer()?;
                let cmd = work_records::Command::prepare(&access, body)?;
                if *product != self.product()
                    || ns != &access.namespace
                    || cmd.workflow != self.workflow()
                    || cmd.kind != "approve"
                {
                    return Err(Error::Access);
                }
                Ok(cmd.operation.into())
            }
            _ => Err(Error::Access),
        }
    }
    pub fn pending(&self, work: &Workspace) -> Result<Vec<Intent>> {
        self.check(work)?;
        let group = if self.namespace().is_some() {
            "records/"
        } else {
            "workflow"
        };
        work.session
            .pending_where(&self.scope(), str::is_empty)?
            .into_iter()
            .map(|(_, op, payload)| {
                let intent = Intent::read_saved(group, &payload)?;
                if self.authorize(&intent)? != op || intent.serialize()? != payload {
                    return Err(Error::Mismatch);
                }
                Ok(intent)
            })
            .collect()
    }
    pub fn stage(&self, work: &Workspace, intent: &Intent) -> Result<()> {
        self.check(work)?;
        if !work.session.remember(
            &self.scope(),
            &self.authorize(intent)?,
            &intent.serialize()?,
        )? {
            return Err(OpenError::Conflict("operation_payload_conflict").into());
        }
        Ok(())
    }
    pub fn submit(&self, work: &Workspace, intent: &Intent) -> Result<Value> {
        self.stage(work, intent)?;
        self.check(work)?;
        let board = work.session.board();
        let result = match intent {
            Intent::Collaborate(body) => board.collaborate(body.clone(), &self.task_access()?),
            Intent::Record { body, .. } => board
                .record(&self.reviewer()?, body)
                .map(work_records::Record::into_display),
            _ => return Err(Error::Access),
        };
        if result.as_ref().is_err_and(finished_without_receipt) {
            self.forget(work, intent)?;
        }
        Ok(result?)
    }
    pub fn lookup(&self, work: &Workspace, intent: &Intent) -> Result<Option<Value>> {
        self.check(work)?;
        let op = self.authorize(intent)?;
        let board = work.session.board();
        let receipt = match intent {
            Intent::Collaborate(_) => {
                board.command_receipt(&intent.command(&self.task_access()?)?)?
            }
            Intent::Record { body, .. } => {
                let access = self.reviewer()?;
                let cmd = work_records::Command::prepare(&access, body)?;
                board
                    .records(&access)
                    .receipt(&op)?
                    .map(|r| cmd.replay(r).map(work_records::Record::into_display))
                    .transpose()?
            }
            _ => return Err(Error::Access),
        };
        if receipt
            .as_ref()
            .is_some_and(|r| r["operation_id"] != op || !r["accepted"].is_boolean())
        {
            return Err(Error::Mismatch);
        }
        Ok(receipt)
    }
    fn forget(&self, work: &Workspace, intent: &Intent) -> Result<()> {
        work.session.forget(
            &self.scope(),
            &self.authorize(intent)?,
            &intent.serialize()?,
        )?;
        Ok(())
    }
    pub fn acknowledge(&self, work: &Workspace, intent: &Intent, receipt: &Value) -> Result<()> {
        if self.lookup(work, intent)?.as_ref() != Some(receipt) {
            return Err(Error::Mismatch);
        }
        self.forget(work, intent)
    }
}
