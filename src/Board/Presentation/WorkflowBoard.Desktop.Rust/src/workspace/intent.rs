use super::{Error, OpenError, Result, Workspace};
use board_composition::{
    Operation, PlanningSnapshot,
    collaboration::{self, Access},
    delivery::{self, ItemDelivery},
    source_archive,
    source_observation::ObservationInput,
    work_records,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

fn authority() -> Access {
    let mut access = Access::local(true);
    access.actor = json!({"kind":"human","subject_id":"local-owner","binding_id":"desktop-owner"});
    access
}

/// Only the operating system account owning this workspace can act as its local owner.
/// A namespace selects data. It never grants a second identity or an approval role.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum RecordSet {
    #[default]
    Human,
    Portable(String),
}

impl RecordSet {
    pub(super) fn access(&self, id: Uuid, principal: &str) -> Result<work_records::Access> {
        match self {
            Self::Human => Ok(work_records::Access::personal(id)),
            Self::Portable(ns) if board_wire::identifier(ns) => Ok(work_records::Access {
                product: id,
                human: false,
                namespace: ns.clone(),
                principal: principal.into(),
                roles: vec!["read".into(), "write".into(), "export".into()],
            }),
            _ => Err(board_wire::Fault::invalid("invalid_namespace").into()),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Intent {
    Observe(Operation<ObservationInput>),
    Deliver(Operation<delivery::Change>),
    Link {
        product: Uuid,
        workflow: String,
        operation: String,
        payload: Value,
    },
    Collaborate(Value),
    #[serde(skip_deserializing)]
    Record {
        product: Uuid,
        set: RecordSet,
        body: work_records::Record,
    },
    Replica(Value),
    Publish(Box<source_archive::Bundle>),
    #[serde(skip_deserializing)]
    Restore {
        product: Uuid,
        operation: Uuid,
        namespace: String,
        archive: work_records::Record,
    },
}

struct Key {
    product: Uuid,
    group: String,
    operation: String,
}

impl Key {
    fn scope(&self) -> String {
        format!("local-owner/work/v1/{}/{}", self.product, self.group)
    }
    fn owned<C>(op: &Operation<C>, group: &str) -> Result<Self> {
        if op.actor != "local-owner" || op.operation_id.is_nil() || op.expected_revision < 0 {
            return Err(Error::Mismatch);
        }
        Ok(Self {
            product: op.product_id,
            group: group.into(),
            operation: op.operation_id.to_string(),
        })
    }
}

impl Intent {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Observe(_) => "外部觀察",
            Self::Deliver(_) => "交付追蹤",
            Self::Link { .. } => "需求關聯",
            Self::Collaborate(_) => "工作流",
            Self::Record {
                set: RecordSet::Human,
                ..
            } => "人工紀錄",
            Self::Record { .. } => "可攜紀錄",
            Self::Replica(_) | Self::Publish(_) => "來源副本",
            Self::Restore { .. } => "可攜套件還原",
        }
    }
    pub(super) fn command<'a>(&self, access: &'a Access) -> Result<collaboration::Command<'a>> {
        let cmd = match self {
            Self::Link {
                product,
                workflow,
                operation,
                payload,
            } => collaboration::Command::plan(
                *product,
                workflow,
                operation,
                payload.clone(),
                access,
            )?,
            Self::Collaborate(body) => collaboration::Command::parse(body.clone(), access)?,
            _ => return Err(Error::Mismatch),
        };
        if cmd.project {
            return Err(Error::Mismatch);
        }
        Ok(cmd)
    }
    fn activation(&self) -> Result<&Value> {
        match self {
            Self::Replica(req) => Ok(req),
            Self::Publish(bundle) => Ok(bundle.activation()),
            _ => Err(Error::Mismatch),
        }
    }
    fn key(&self, principal: &str) -> Result<Key> {
        let key = match self {
            Self::Observe(op) => Key::owned(op, "catalog")?,
            Self::Deliver(op) => Key::owned(op, "delivery")?,
            Self::Link { .. } | Self::Collaborate(_) => {
                let authority = authority();
                let cmd = self.command(&authority)?;
                Key {
                    product: cmd.id,
                    group: "workflow".into(),
                    operation: cmd.operation().into(),
                }
            }
            Self::Record { product, set, body } => {
                let a = set.access(*product, principal)?;
                let cmd = work_records::Command::prepare(&a, body)?;
                Key {
                    product: *product,
                    group: format!("records/{}/{}", a.principal, a.scope()),
                    operation: cmd.operation.into(),
                }
            }
            Self::Restore {
                product,
                namespace,
                archive,
                operation,
            } => {
                if operation.is_nil()
                    || archive["manifest"]["namespace"] != *namespace
                    || !board_wire::identifier(namespace)
                {
                    return Err(Error::Mismatch);
                }
                Key {
                    product: *product,
                    group: format!("restore/{principal}/{namespace}"),
                    operation: operation.to_string(),
                }
            }
            Self::Replica(_) | Self::Publish(_) => {
                let req = self.activation()?;
                let parsed = source_archive::Request::parse(req, false)?;
                let source_archive::Operation::Command(cmd) = parsed.operation else {
                    return Err(Error::Mismatch);
                };
                Key {
                    product: parsed.project,
                    group: "replica".into(),
                    operation: cmd.id.into(),
                }
            }
        };
        if key.product.is_nil() {
            return Err(Error::Mismatch);
        }
        Ok(key)
    }
    pub fn target(&self) -> Result<(Uuid, String)> {
        let parsed = |v: &Value| -> Result<Uuid> {
            v.as_str()
                .ok_or(Error::Mismatch)?
                .parse()
                .map_err(|_| Error::Mismatch)
        };
        let op = |v: &Value| -> Result<String> {
            v["operation_id"]
                .as_str()
                .map(String::from)
                .ok_or(Error::Mismatch)
        };
        Ok(match self {
            Self::Observe(o) => (o.product_id, o.operation_id.to_string()),
            Self::Deliver(o) => (o.product_id, o.operation_id.to_string()),
            Self::Link {
                product, operation, ..
            } => (*product, operation.clone()),
            Self::Collaborate(r) => (parsed(&r["workflow_ref"]["project_id"])?, op(r)?),
            Self::Record { product, body, .. } => (
                *product,
                body["operation_id"].as_str().ok_or(Error::Mismatch)?.into(),
            ),
            Self::Replica(_) | Self::Publish(_) => {
                let r = self.activation()?;
                (parsed(&r["project_ref"]["project_id"])?, op(r)?)
            }
            Self::Restore {
                product, operation, ..
            } => (*product, operation.to_string()),
        })
    }
    // Record and restore journals carry exact numeric tokens. Decode those
    // variants with the same reader used for persisted events and packages.
    pub(super) fn read_saved(group: &str, text: &str) -> Result<Self> {
        let is_record = group.starts_with("records/");
        if !is_record && !group.starts_with("restore/") {
            return serde_json::from_str(text).map_err(|_| Error::Mismatch);
        }
        let mut stored = work_records::Record::read_saved(text).map_err(|_| Error::Mismatch)?;
        let fields = stored
            .get_mut(if is_record { "Record" } else { "Restore" })
            .filter(|v| v.is_object())
            .ok_or(Error::Mismatch)?;
        let uuid = |key: &str| {
            fields[key]
                .as_str()
                .and_then(|s| s.parse().ok())
                .ok_or(Error::Mismatch)
        };
        let product = uuid("product")?;
        if is_record {
            Ok(Self::Record {
                product,
                set: serde_json::from_value(fields["set"].take().into_display())
                    .map_err(|_| Error::Mismatch)?,
                body: fields["body"].take(),
            })
        } else {
            Ok(Self::Restore {
                product,
                operation: uuid("operation")?,
                namespace: fields["namespace"].as_str().ok_or(Error::Mismatch)?.into(),
                archive: fields["archive"].take(),
            })
        }
    }
    pub(super) fn confirmation<'a>(
        &self,
        scope: String,
        received: &'a Value,
    ) -> Result<board_composition::desktop::Confirmation<'a>> {
        Ok(board_composition::desktop::Confirmation {
            scope,
            payload: self.serialize()?,
            received,
        })
    }
    // Use the exact journal representation, including scope, operation and
    // payload. The editor should not retain a second copy of a large import.
    #[cfg(feature = "gui")]
    pub(crate) fn journal_fingerprint(&self) -> Result<String> {
        self.serialize().map(board_wire::digest)
    }
    pub(super) fn serialize(&self) -> Result<String> {
        serde_json::to_string(self).map_err(|_| Error::Mismatch)
    }
}

// Some commands fail before creating any receipt. A storage fault or an
// authorization change is never proof of rejection. The independent review
// rule is a definitive business refusal for this exact author and workflow.
pub(super) fn finished_without_receipt(error: &OpenError) -> bool {
    match error {
        OpenError::Invalid(_) | OpenError::Missing(_) | OpenError::Conflict(_) => true,
        OpenError::Refused(f) => {
            f.error == "independent_approval_required"
                || matches!(
                    f.category,
                    "bad_request"
                        | "invalid"
                        | "not_found"
                        | "conflict"
                        | "limit_exceeded"
                        | "unsupported"
                )
        }
        _ => false,
    }
}

impl Workspace {
    pub fn overview(&self, id: Uuid) -> Result<board_composition::ProductOverview> {
        Ok(self.session.board().overview(id, &authority())?)
    }
    pub fn supporting_work(&self, id: Uuid) -> Result<board_composition::collaboration::CardWork> {
        Ok(self.session.board().supporting_work(id, &authority())?)
    }
    pub fn delivery_board(&self, id: Uuid) -> Result<board_composition::DeliveryBoard> {
        Ok(self.session.board().delivery_board(id, &authority())?)
    }
    pub fn snapshot(&self, id: Uuid) -> Result<PlanningSnapshot> {
        Ok(self.session.board().snapshot(id, &authority())?)
    }
    pub fn item_delivery(
        &self,
        id: Uuid,
        item: Uuid,
        recipient: Option<&str>,
        env: Option<&str>,
    ) -> Result<ItemDelivery> {
        Ok(self
            .session
            .board()
            .item_delivery(id, item, recipient, env)?)
    }
    pub fn review_snapshot(
        &self,
        id: Uuid,
        workflow: Option<&str>,
    ) -> Result<(PlanningSnapshot, Option<Value>)> {
        Ok(self
            .session
            .board()
            .review_snapshot(id, workflow, &authority())?)
    }
    pub fn review(&self, id: Uuid, workflow: &str, revision: i64) -> Result<Value> {
        Ok(self
            .session
            .board()
            .review(id, workflow, revision, &authority())?)
    }
    pub fn query(&self, request: &Value) -> Result<Value> {
        Ok(self.session.board().query(request, &authority())?)
    }
    pub fn replica(&self, request: &Value) -> Result<Value> {
        Ok(self.session.board().replica(request, true, &authority())?)
    }
    pub fn versions(&self, id: Uuid) -> Result<Vec<source_archive::VersionInfo>> {
        Ok(self.session.board().versions(id, &authority())?)
    }
    pub fn version_file(
        &self,
        id: Uuid,
        identity: &source_archive::Identity,
        path: &str,
    ) -> Result<Vec<u8>> {
        Ok(self
            .session
            .board()
            .version_file(id, identity, path, &authority())?)
    }
    pub fn namespaces(&self, id: Uuid) -> Result<Vec<String>> {
        Ok(self
            .session
            .board()
            .records(&work_records::Access::personal(id))
            .desktop_namespaces()?)
    }
    pub fn records(&self, id: Uuid, set: &RecordSet) -> Result<Vec<work_records::Record>> {
        Ok(self
            .session
            .board()
            .records(&set.access(id, self.session.principal())?)
            .list()?)
    }
    pub fn record_directory(
        &self,
        id: Uuid,
        set: &RecordSet,
        search: &work_records::Search,
        anchor: Option<&str>,
    ) -> Result<work_records::Page<work_records::Listing>> {
        Ok(self
            .session
            .board()
            .records(&set.access(id, self.session.principal())?)
            .directory(search, anchor)?)
    }
    pub fn record_context(&self, id: Uuid, set: &RecordSet, workflow: &str) -> Result<Value> {
        Ok(self
            .session
            .board()
            .records(&set.access(id, self.session.principal())?)
            .context(workflow)?
            .into_display())
    }
    pub fn record_document(
        &self,
        id: Uuid,
        set: &RecordSet,
        workflow: &str,
        document: &str,
        revision: i32,
    ) -> Result<Value> {
        Ok(self
            .session
            .board()
            .records(&set.access(id, self.session.principal())?)
            .document(workflow, document, revision)?
            .into_display())
    }

    fn visible(&self, group: &str) -> bool {
        let Some((kind, path)) = group.split_once('/') else {
            return true;
        };
        match kind {
            "records" | "restore" => path.split_once('/').is_some_and(|(principal, _)| {
                principal == self.session.principal()
                    || kind == "records" && principal == "local-owner"
            }),
            _ => true,
        }
    }

    pub fn unfinished(&self) -> Result<std::collections::HashMap<Uuid, super::Unconfirmed>> {
        let mut by_product = std::collections::HashMap::<Uuid, super::Unconfirmed>::new();
        for (scope, count) in self.session.pending_counts()? {
            let (id, planning) = if let Some(rest) = scope.strip_prefix("local-owner/work/v1/") {
                let (id, group) = rest.split_once('/').ok_or(Error::Mismatch)?;
                if !self.visible(group) {
                    continue;
                }
                (id, false)
            } else if let Some(id) = scope.strip_prefix("local-owner/planning/v1/") {
                (id, true)
            } else {
                continue;
            };
            let bucket = by_product
                .entry(id.parse().map_err(|_| Error::Mismatch)?)
                .or_default();
            if planning {
                bucket.planning += count
            } else {
                bucket.work += count
            }
        }
        Ok(by_product)
    }
    pub fn intents(&self, id: Uuid) -> Result<Vec<Intent>> {
        let prefix = format!("local-owner/work/v1/{id}/");
        self.session
            .pending_where(&prefix, |group| self.visible(group))?
            .into_iter()
            .map(|(scope, operation, body)| {
                let intent =
                    Intent::read_saved(scope.strip_prefix(&prefix).ok_or(Error::Mismatch)?, &body)?;
                let key = intent.key(self.session.principal())?;
                if key.scope() != scope || key.operation != operation || intent.serialize()? != body
                {
                    return Err(Error::Mismatch);
                }
                Ok(intent)
            })
            .collect()
    }

    /// Persist separately so a crash before the business transaction can be distinguished
    /// from a committed change with a lost notification.
    pub fn stage(&self, intent: &Intent) -> Result<()> {
        let key = intent.key(self.session.principal())?;
        if !self
            .session
            .remember(&key.scope(), &key.operation, &intent.serialize()?)?
        {
            return Err(OpenError::Conflict("operation_payload_conflict").into());
        }
        Ok(())
    }
    pub fn submit(&self, intent: &Intent) -> Result<Value> {
        self.stage(intent)?;
        let access = authority();
        let board = self.session.board();
        let result = match intent {
            Intent::Observe(op) => board.replace_catalog(op).map(|r| json!(r)),
            Intent::Deliver(op) => board.deliver(op).map(|r| json!(r)),
            Intent::Link {
                product,
                workflow,
                operation,
                payload,
            } => board.link(*product, workflow, operation, payload.clone(), &access),
            Intent::Collaborate(body) => board.collaborate(body.clone(), &access),
            Intent::Publish(bundle) => board.publish(bundle, &access),
            Intent::Replica(body) => board.replica(body, false, &access),
            Intent::Restore {
                product,
                namespace,
                operation,
                archive,
            } => {
                let a = RecordSet::Portable(namespace.clone())
                    .access(*product, self.session.principal())?;
                board
                    .records(&a)
                    .import(
                        archive,
                        &board_composition::now(),
                        Some(&operation.to_string()),
                    )
                    .map(work_records::Record::into_display)
            }
            Intent::Record { product, set, body } => board
                .record(&set.access(*product, self.session.principal())?, body)
                .map(work_records::Record::into_display),
        };
        if result.as_ref().is_err_and(finished_without_receipt) {
            self.forget_intent(intent)?
        }
        Ok(result?)
    }
    fn forget_intent(&self, intent: &Intent) -> Result<()> {
        let key = intent.key(self.session.principal())?;
        Ok(self
            .session
            .forget(&key.scope(), &key.operation, &intent.serialize()?)?)
    }
    pub fn lookup(&self, intent: &Intent) -> Result<Option<Value>> {
        self.resolve(intent, None)
    }
    pub fn acknowledge(&self, intent: &Intent, received: &Value) -> Result<()> {
        self.resolve(intent, Some(received)).map(drop)
    }
    fn resolve(&self, intent: &Intent, received: Option<&Value>) -> Result<Option<Value>> {
        let principal = self.session.principal();
        let key = intent.key(principal)?;
        let confirmation = received
            .map(|r| intent.confirmation(key.scope(), r))
            .transpose()?;
        let decision = self.session.decision(&key.operation, confirmation);
        let found = match intent {
            Intent::Observe(op) => decision.observation(op),
            Intent::Deliver(op) => decision.delivery(op),
            Intent::Link { .. } | Intent::Collaborate(_) => {
                decision.collaboration(&intent.command(&authority())?)
            }
            Intent::Record { product, set, body } => {
                let access = set.access(*product, principal)?;
                decision.record(&work_records::Command::prepare(&access, body)?)
            }
            Intent::Restore {
                product,
                namespace,
                archive,
                ..
            } => {
                let access = RecordSet::Portable(namespace.clone()).access(*product, principal)?;
                decision.restore(&access, archive)
            }
            Intent::Replica(_) | Intent::Publish(_) => {
                if let Intent::Publish(bundle) = intent {
                    bundle.validate()?;
                }
                decision.replica(&authority(), intent.activation()?)
            }
        };
        Ok(found?)
    }
}
