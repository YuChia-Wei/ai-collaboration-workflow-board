import assert from "node:assert/strict";
import { mkdir, mkdtemp } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { startBoard } from "../../../Tooling/Local/run.mjs";

const scratch = process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(scratch, {recursive:true});
const data = await mkdtemp(join(scratch,"gateway-"));
const board = await startBoard({port:0, database:join(data,"board.sqlite")});
try {
  assert.equal((await fetch(board.backend+"/api/local/access")).status,403);
  assert.equal((await fetch(board.frontend+"/api/local/products")).status,404);
  for (const asset of ["/","/app.js","/app.css"]) {
    const origin = await fetch(board.frontend+asset), published = await fetch(board.url+asset);
    assert.equal(published.status,200);
    assert.equal(await origin.text(),await published.text());
  }
  assert.deepEqual(await (await fetch(board.url+"/api/local/access")).json(),{
    canPlan:true,actor:"local-owner",owner:"local-owner",
    actorRef:{subject_id:"local-owner",kind:"agent",binding_id:"local-board"}
  });
} finally { await board.stop(); }

process.env.Board__Access = "ReadOnly";
const reader = await startBoard({port:0,database:join(data,"board.sqlite")});
try {
  assert.equal((await (await fetch(reader.url+"/api/local/access")).json()).canPlan,false);
  const product = reader.url+"/api/local/products/"+crypto.randomUUID();
  for (const target of [product,product+"/name",product+"/backlog/operations/"+crypto.randomUUID()]) {
    const result=await fetch(target,{method:"PUT",headers:{"Content-Type":"application/json"},body:"{}"});
    assert.equal(result.status,403);
  }
  assert.equal((await fetch(reader.url+"/api/local/products")).status,200);
} finally { await reader.stop(); }
console.log("PASS gateway entry, static assets and read-only Board access");
