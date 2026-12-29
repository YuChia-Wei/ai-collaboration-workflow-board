use crate::{
    Board, OpenError,
    collaboration::Access,
    planning_error,
    source_archive::{self, Bundle, Identity, Operation, Publication, Request, VersionInfo},
};
use board_wire::Fault;
use serde_json::Value;
use sources_sqlite::source_archive::Store;
use std::path::Path;
use uuid::Uuid;

pub fn prepare_publication(folder: &Path, request: Publication) -> Result<Bundle, OpenError> {
    Ok(request.prepare(archive_files::snapshot_folder(folder)?)?)
}

pub(super) fn authorize(access: &Access, writing: bool) -> Result<(), OpenError> {
    access.require("read")?;
    if access.actor["binding_id"].is_null() {
        return Err(Fault::new("unauthorized", "unauthenticated").into());
    }
    if writing && !access.can("plan") {
        return Err(Fault::forbidden("plan_required").into());
    }
    Ok(())
}

pub(super) fn on_project<T>(
    tx: &rusqlite::Transaction<'_>,
    project: Uuid,
    access: &Access,
    job: impl FnOnce(&Store<'_, '_>) -> Result<T, OpenError>,
) -> Result<T, OpenError> {
    if planning_sqlite::product_registry::find(tx, project)
        .map_err(planning_error)?
        .is_none()
    {
        return Err(Fault::missing("project_not_found").into());
    }
    job(&Store {
        tx,
        owner: &access.owner,
        project: &project.to_string(),
    })
}

impl Board {
    fn scoped_archive<T>(
        &self,
        project: Uuid,
        access: &Access,
        writing: bool,
        job: impl FnOnce(&Store<'_, '_>) -> Result<T, OpenError>,
    ) -> Result<T, OpenError> {
        let transaction = |tx: &rusqlite::Transaction<'_>| on_project(tx, project, access, job);
        if writing {
            self.database.write(transaction)
        } else {
            self.database.read(transaction)
        }
    }
    pub fn replica(
        &self,
        envelope: &Value,
        query: bool,
        access: &Access,
    ) -> Result<Value, OpenError> {
        authorize(access, !query)?;
        let req = Request::parse(envelope, query)?;
        self.scoped_archive(req.project, access, !query, |store| match req.operation {
            Operation::Command(cmd) => {
                let digest = source_archive::request_digest(envelope, &access.owner, &access.actor);
                source_archive::execute(store, req.reference, cmd, &digest)
            }
            op => source_archive::query(store, req.reference, op, access.can("plan")),
        })
    }
    pub fn publish(&self, bundle: &Bundle, access: &Access) -> Result<Value, OpenError> {
        authorize(access, true)?;
        let req = Request::parse(bundle.activation(), false)?;
        self.scoped_archive(req.project, access, true, |store| {
            bundle.publish(store, &access.owner, &access.actor)
        })
    }
    pub fn versions(&self, project: Uuid, access: &Access) -> Result<Vec<VersionInfo>, OpenError> {
        authorize(access, false)?;
        self.scoped_archive(project, access, false, |store| store.published())
    }
    pub fn version_file(
        &self,
        project: Uuid,
        identity: &Identity,
        path: &str,
        access: &Access,
    ) -> Result<Vec<u8>, OpenError> {
        authorize(access, false)?;
        self.scoped_archive(project, access, false, |store| {
            source_archive::read_file(store, identity.key(), path)
        })
    }
}
