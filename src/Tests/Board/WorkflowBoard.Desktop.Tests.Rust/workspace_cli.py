"""Run against a built wb-workspace with a disposable Framework contract double."""
from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile


# Loaded by a new isolated interpreter. The stub actively tries to write, bypass
# the connection factory, access a different store and observe caller secrets.
PROVIDER = r'''
import base64, hashlib, json, os, sqlite3, subprocess, sys
from pathlib import Path

def digest(data):
    return hashlib.sha256(data).hexdigest()

def encode(obj):
    return json.dumps(obj, sort_keys=True, ensure_ascii=False, separators=(",", ":")).encode()

# The two families deliberately share a human ID. Only the mapped unit
# and revision should determine which task and document are visible.
NAME = "demo-login"
STATE = encode({"tasks":[{"id":"n1","title":"登入設計","status":"completed",
                          "result":{"summary":"設計完成"}}]})
IDENTITY = {"workflow_ref":{"provider_id":"local","store_id":"framework-workflows",
                            "workflow_id":NAME}, "revision":"sha256:"+digest(STATE)}

class WorkflowRecords:
    def __init__(self, root, config):
        db = Path(config["stores"]["local"]["database"])
        assert sys.flags.isolated and sys.dont_write_bytecode
        assert "WB_SECRET" not in os.environ
        subprocess.run(["git", "--version"], check=True, capture_output=True, timeout=10)
        uri = db.as_uri()
        with sqlite3.connect(uri + "?mode=rw", uri=True) as conn:
            assert conn.execute("PRAGMA query_only").fetchone() == (1,)
            assert conn.execute("SELECT n FROM probe").fetchall() == [(42,)]
            conn.execute("PRAGMA query_only=OFF")
            try:
                conn.execute("DELETE FROM probe")
            except sqlite3.OperationalError:
                pass
            else:
                raise AssertionError("writable")
        conn.close()
        for factory, location in ((sqlite3.connect, uri + ".other?mode=rw"),
                                  (sqlite3.dbapi2.connect, uri + "?mode=rw")):
            try:
                factory(location, uri=True)
            except (ValueError, PermissionError):
                continue
            raise AssertionError("unexpected connection")

    def execute(self, req):
        assert req["contract_version"] == "workflow-records/1"
        if req["operation"] == "context":
            assert req["workflow_ref"] == IDENTITY["workflow_ref"]
            return {"status":"ok","result":IDENTITY}
        assert req["operation"] == "find" and req["provider_id"] == "local"
        return {"status":"ok","result":{"items":[IDENTITY],"next_offset":None}}

class SourceStore:
    def __init__(self, root, config):
        self.units = {}
        self.add("native-workflow", "登入規劃", {"_native/state.json":STATE})
        self.add("archive-workflow", "登入體驗", {
            "tasks/test.json":encode({"id":"t1","title":"登入測試","description":"確認錯誤訊息",
                "status":"completed","result":{"summary":"測試完成"}}),
            "docs/report.md":("驗證步驟\n" + "藍"*2800 + "文件結尾").encode(),
            "data.bin":bytes([255,0,45])})

    def add(self, kind, title, files):
        name = NAME
        remote = "unit-" + digest((kind + "\0" + name).encode())
        manifest = {"source":{"kind":kind,"original_workflow_id":name,
              "mapping_version":"source-store-mapping/1","repository_id":"ai-collaboration-framework"},
            "workflow":{"id":remote,"kind":kind,"original_id":name,"title":title,"status":"completed"},
            "files":[{"path":k,"size":len(v),"mode":"100644","sha256":"sha256:"+digest(v)}
                     for k,v in sorted(files.items())]}
        if kind == "native-workflow":
            manifest["source"]["native_revision"] = IDENTITY["revision"]
        snapshot = "snapshot-" + digest(encode(manifest))
        revision = "native-" + digest(STATE) if kind == "native-workflow" else snapshot
        head = {"snapshot_id":snapshot, "source_revision":revision, "kind":kind,
                "workflow_id":name, "remote_workflow_id":remote}
        self.units[snapshot] = head, manifest, files

    def execute(self, req):
        assert req["contract_version"] == "workflow-records/source-store/1"
        assert req["store_ref"] == {"provider_id":"local","store_id":"framework-workflows"}
        op = req["operation"]
        if op == "source-list":
            result = {"items":[unit[0] for unit in self.units.values()],"next_offset":None}
        else:
            head, manifest, files = self.units[req["snapshot_id"]]
            if op == "source-read":
                result = dict(head, manifest=manifest, title=manifest["workflow"]["title"],
                              original_status=manifest["workflow"]["status"])
            else:
                assert op == "source-chunk" and req["index"] == 0
                body = files[req["path"]]
                result = dict(snapshot_id=req["snapshot_id"],path=req["path"],index=0,
                    chunk_hash="sha256:"+digest(body),content_base64=base64.b64encode(body).decode())
        return {"status":"ok","result":result}
'''


def exercise(exe, root, output):
    def run(args, failure=None):
        result = subprocess.run([exe, *args], cwd=root, env=dict(os.environ, WB_SECRET="do-not-forward"),
                                capture_output=True, timeout=30)
        assert (result.returncode == 0) == (failure is None), result
        assert not (result.stdout if failure else result.stderr)
        reply = json.loads(result.stderr if failure else result.stdout)
        assert reply.get("error") == failure, reply
        assert "登入" not in str(reply) and str(root) not in str(reply)
        return reply

    package = root / "src/skills/workflow-records/tools/workflow_records"
    package.mkdir(parents=True)
    (package / "__init__.py").write_text(PROVIDER, encoding="utf-8")
    (package / "source_contract.py").write_text("from json import loads as parse", encoding="utf-8")
    (package / "source_store.py").write_text("from . import SourceStore", encoding="utf-8")
    db = root / "real #1.sqlite"
    with closing(sqlite3.connect(db)) as conn:
        conn.executescript("CREATE TABLE probe(n INTEGER); INSERT INTO probe VALUES(42);")
    before = db.read_bytes()
    config = root / "config.json"
    args = ["framework", "--python", sys.executable, "--root", root,
            "--config", config, "--output", output]
    config.write_text("{broken", encoding="utf-8")
    run(args, "invalid_config")
    store = {"kind": "local", "database": str(db), "repository_id": "ai-collaboration-framework",
             "store_id": "different"}
    settings = {"default_provider": "local", "stores": {"local": store}}
    config.write_text(json.dumps(settings), encoding="utf-8")
    run(args, "wrong_store")
    store["store_id"] = "framework-workflows"
    config.write_text(json.dumps(settings), encoding="utf-8")
    plan = run(args)
    assert plan["native"] == plan["history"] == 1 and not output.exists()
    run([*args, "--apply", "stale"], "source_changed")
    assert not output.exists()
    report = run([*args, "--apply", plan["fingerprint"]])
    assert report["fingerprint"] == plan["fingerprint"] and report["units"] == 2
    assert report["files"] == 4 and report["tasks"] == report["results"] == 2
    assert db.read_bytes() == before
    assert list(root.glob("*.sqlite*")) == [db]
    assert not (package / "__pycache__").exists()
    config.unlink()
    db.unlink()
    assert run(["verify", "--workspace", output]) == report
    if output.parent == root:
        with closing(sqlite3.connect(output / "source-replica.sqlite")) as conn:
            conn.execute("UPDATE replica_chunks SET content=zeroblob(length(content)) WHERE path='data.bin'")
            conn.commit()
        run(["verify", "--workspace", output], "invalid_replica")
    print("Framework child isolation, preview, publication and offline read-back passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="workspace 測試 ") as temp:
        path = Path(temp).resolve()
        exercise(Path(sys.argv[1]).absolute(), path,
                 Path(sys.argv[2]).resolve() if len(sys.argv) == 3 else path / "workspace")
