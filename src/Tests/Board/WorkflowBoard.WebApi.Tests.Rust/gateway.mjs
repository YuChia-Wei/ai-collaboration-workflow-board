import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { selectedBoard } from "../../Acceptance/board.mjs";
import { verifyHandoff } from "../../Conformance/WorkRecords/gateway.mjs";
import { sqliteFaults } from "../../Conformance/Board/sqlite.mjs";

const start = selectedBoard();

// The first forwarded request can arrive as separate header and body packets.
// A rejected command must still return the API's denial through a cold Gateway.
const scratch = process.env.BOARD_TEST_SCRATCH || tmpdir();
await mkdir(scratch, { recursive: true });
const folder = await mkdtemp(join(scratch, "gateway-first-"));
let board;
try {
  board = await start({ port: 0, database: join(folder, "board.sqlite") });
  const response = await fetch(board.url + "/api/local/collaboration/commands", {
    method: "POST",
    headers: { "Content-Type": "application/json", Authorization: "Bearer " + randomBytes(32).toString("hex") },
    body: JSON.stringify({ command: "workflow.create", payload: { title: "拒絕".repeat(160) } }),
    signal: AbortSignal.timeout(10000),
  });
  assert.equal(response.status, 401);
  assert.deepEqual(await response.json(), { error: "signin_required", category: "unauthenticated", details: {} });
  console.log("PASS first unauthorized POST reaches the client as 401 through YARP");
} finally {
  await board?.stop();
  await rm(folder, { recursive: true, force: true, maxRetries: 3 });
}
await verifyHandoff(start, sqliteFaults("rust"));
