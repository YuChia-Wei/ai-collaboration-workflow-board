import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as delay } from "node:timers/promises";

// Only the scratch-database hooks know either schema. Never infer the API from a failed query.
export function sqliteFaults(profile) {
  assert.ok(profile === "reference" || profile === "rust");
  const receipts = profile === "rust" ? "collaboration_operations" : "collaboration_receipts";

  function apply(file, sql, keepOpen = false) {
    const db = new DatabaseSync(file);
    try {
      if (profile === "rust") {
        assert.equal(db.prepare("PRAGMA application_id").get().application_id, 0x57425257,
          "Expected a Rust Web API scratch database");
      }
      db.exec(sql);
      if (keepOpen) return db;
    } catch (error) {
      db.close();
      throw error;
    }
    db.close();
  }

  return {
    blockReceiptWrites(file) {
      apply(file, "CREATE TRIGGER stop_receipts BEFORE INSERT ON " + receipts +
        " BEGIN SELECT RAISE(ABORT, 'simulated write failure'); END");
      return () => apply(file, "DROP TRIGGER stop_receipts");
    },
    inspectRestore(file) {
      const db = apply(file, `CREATE TRIGGER hold_restore BEFORE INSERT ON record_operations BEGIN
        SELECT max(x) FROM (WITH RECURSIVE hold(x) AS
        (VALUES(0) UNION ALL SELECT x+1 FROM hold WHERE x<100000000) SELECT x FROM hold);
      END;`, true);
      return {
        async writerVisible() {
          const deadline = Date.now() + 10000;
          while (Date.now() < deadline) {
            await delay(10);
            try { db.exec("BEGIN IMMEDIATE; ROLLBACK"); }
            catch (error) {
              if (error.errcode !== 5) throw error;
              return true;
            }
          }
          return false;
        },
        storeCount: () => db.prepare("SELECT count(*) AS n FROM record_stores").get().n,
        resume: () => db.exec("DROP TRIGGER hold_restore"),
        close: () => db.close(),
      };
    },
  };
}
