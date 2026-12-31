"""Private, isolated child of wb-workspace, not a general Framework command runner."""
import json
import sqlite3
import stat
import sys
from pathlib import Path


def emit(response):
    data = json.dumps(response, ensure_ascii=False, allow_nan=False, separators=(",", ":"))
    sys.stdout.buffer.write(data.encode("utf-8") + b"\n")
    sys.stdout.buffer.flush()


def serve():
    # Explicitly supplied, trusted Framework source checkout and interpreter.
    # Never import code from the data directory or an archived workflow.
    root, config = (Path(arg) for arg in sys.argv[1:3])
    tools = root
    for component in ("src", "skills", "workflow-records", "tools", "workflow_records"):
        tools /= component
        info = tools.lstat()
        if not stat.S_ISDIR(info.st_mode) or (
                getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
            return "invalid_framework"
    tools = tools.parent
    sys.path.insert(0, str(tools))
    from workflow_records.source_contract import parse

    if config.stat().st_size > 2_097_152:
        return "invalid_config"
    try:
        selection = parse(config.read_bytes())
        local = selection["stores"]["local"]
        if not isinstance(local, dict) or not isinstance(local.get("database"), str):
            return "invalid_config"
    except Exception:
        return "invalid_config"
    if (selection.get("default_provider") != "local" or local.get("kind") != "local"
            or local.get("store_id") != sys.argv[3] or local.get("repository_id") != sys.argv[4]):
        return "wrong_store"
    database = Path(local["database"])
    if not database.is_absolute() or database.is_symlink() or not database.is_file():
        return "invalid_database"
    initial = database.stat()
    uri = database.as_uri()
    connect = sqlite3.connect

    # The source runtime shares one connection factory between reads and writes.
    # Narrow it in this child only. Refuse any new URI or fallback provider.
    def readonly(filename, *args, **kwargs):
        if filename not in (uri + "?mode=rw", uri + "?mode=ro") or not kwargs.get("uri"):
            raise ValueError("unexpected connection")
        current = database.stat()
        if (current.st_dev, current.st_ino) != (initial.st_dev, initial.st_ino):
            raise ValueError("replaced database")
        con = connect(uri + "?mode=ro", *args, **kwargs)
        con.execute("PRAGMA query_only=ON")
        con.execute("PRAGMA trusted_schema=OFF")
        return con

    def guard(event, args):
        if event == "sqlite3.connect" and args[0] != uri + "?mode=ro":
            raise PermissionError("unexpected connection")

    sys.addaudithook(guard)
    sqlite3.connect = readonly
    from workflow_records import WorkflowRecords
    from workflow_records.source_store import SourceStore

    records, source = WorkflowRecords(root, selection), SourceStore(str(root), selection)
    store = {"provider_id": "local", "store_id": local["store_id"]}
    while True:
        raw = sys.stdin.buffer.readline(65_537)
        if not raw:
            return None
        if len(raw) > 65_536 or not raw.endswith(b"\n"):
            return "invalid_request"
        request = json.loads(raw)
        op = request.get("operation")
        if op in ("source-list", "source-read", "source-chunk"):
            request.update(contract_version="workflow-records/source-store/1", store_ref=store)
            reply = source.execute(request)
        elif op in ("find", "context"):
            if op == "find":
                request["provider_id"] = "local"
            else:
                request["workflow_ref"].update(store)
            request.update(contract_version="workflow-records/1")
            reply = records.execute(request)
        else:
            return "invalid_operation"
        if reply.get("status") != "ok":
            return "framework_read_failed"
        result = reply["result"]
        if op == "context":
            result = {key: result[key] for key in ("workflow_ref", "revision")}
        elif op in ("find", "source-list"):
            keys = (("workflow_ref", "revision") if op == "find" else
                    ("snapshot_id", "kind", "workflow_id", "remote_workflow_id", "source_revision"))
            result = {"items": [{key: row[key] for key in keys} for row in result["items"]],
                      "next_offset": result["next_offset"]}
        elif op == "source-read":
            result.pop("synchronization", None)
        emit({"result": result})


try:
    failure = serve()
except Exception:
    failure = "framework_unavailable"
if failure:
    emit({"error": failure})
    sys.exit(1)
