import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { products } from "../../Performance/fixture.mjs";

// Guid route constraints and query values have different syntax from a JSON body.
function guidForms(value) {
  const [a, b, c, d, e] = value.split("-");
  const bytes = (d + e).match(/../g).map(v => "0x" + v).join(",");
  const hex = "{0x" + a + ",0x" + b + ",0x" + c + ",{" + bytes + "}}";
  return [value, value.toUpperCase(), value.replaceAll("-", ""), "(" + value + ")", "{" + value + "}",
    hex, hex.toUpperCase(), " " + value + "\t", "urn:uuid:" + value, "[" + value + "]",
    "(" + value.replaceAll("-", "") + ")", "{" + value.replaceAll("-", "") + "}", "(" + value + " )",
    value + "foo", "x" + value.slice(1)];
}

export async function routeValues(send) {
  const id = randomUUID(), op = randomUUID();
  const path = products + "/" + id;
  const receipt = await send("/API/LOCAL/Products/" + id, "PUT", { operationId: op, expectedRevision: 0, name: "查詢" });
  assert.equal(receipt.product.id, id);
  for (const [index, value] of guidForms(id).entries()) {
    const product = await send(products + "/" + encodeURIComponent(value));
    const lookup = await send(path + "/OPerations/" + encodeURIComponent(guidForms(op)[index]));
    await send(products + "?cursor=" + encodeURIComponent(value));
    assert.deepEqual(product, index < 8 ? receipt.product : "");
    assert.deepEqual(lookup, index < 8 ? receipt : "");
  }
  const records = path + "/ReCoRdS/human";
  for (const url of ["/api/loc%61l/%61ccess", "/%41pi/local/products", "/api/local/%70roducts/",
    "/api/local/access//", "/MCP", path + "/records/HUMAN/workflows",
    path + "/operations/invalid", records + "/documents/D/%201%20?workflow_id=W"]) {
    for (const method of ["GET", "HEAD", "OPTIONS"]) await send(url, method);
  }

  // All are legal, distinct, persisted operation IDs. A path separator cannot
  // address a slash-containing ID. A literal encoded slash retains its casing.
  const saved = new Map();
  for (const [index, operation_id] of ["Commands", "commands", "a/b", "a%2Fb", "a%2fb", "a+b", "a b",
    "三", "a?b", "a%3Fb", "a#b", "a%23b"].entries()) {
    const workflow_id = "TA" + index;
    const reply = await send(records + "/Commands", "POST", {
      service_contract_version: "framework-board/1", workflow_id, operation_id,
      type: "create_workflow", expected_revision: 0, payload: {
        title: "排班", goal: "核對", authorized_scope: "門診", workflow_kind: "audit",
        owner_skill: "ops", next_step: "排班", next_owner: "ops",
      },
    });
    assert.equal(reply.accepted, true);
    assert.equal(reply.workflow_id, workflow_id);
    assert.equal(reply.operation_id, operation_id);
    assert.match(reply.payload_hash, /^[a-f0-9]{64}$/);
    saved.set(operation_id, reply);
    await send(records + "/WORKFLOWS/" + workflow_id + "/Context");
  }
  for (const id of ["Commands", "commands", "a%2Fb", "a%2fb", "a+b", "a b", "三", "a?b", "a%3Fb", "a#b", "a%23b"]) {
    assert.deepEqual(await send(records + "/operations/" + encodeURIComponent(id)), saved.get(id));
  }
  for (const literal of ["a%2Fb", "a%2fb"]) {
    assert.deepEqual(await send(records + "/operations/" + literal), saved.get(literal));
  }
}

// Each storage space mints its own opaque tokens. Follow each chain to the end
// and compare every page with the products actually created in this run.
export async function directoryPages(request, registered) {
  const all = [...registered.keys()].sort().map(id => registered.get(id));
  assert.ok(all.length > 400);
  const seen = new Set();
  let cursor = null;
  let count = 0;
  for (let i = 0; i < all.length; i += 50) {
    const suffix = cursor ? "?cursor=" + encodeURIComponent(cursor) : "";
    const reply = await request("/%41pi/local/products" + suffix, "GET");
    const { nextCursor } = reply.body;
    assert.deepEqual(reply, {
      status: 200, type: "application/json; charset=utf-8",
      body: { items: all.slice(i, i + 50), nextCursor },
    });
    assert.deepEqual(await request("/api/local/%70roducts/" + suffix, "GET"), reply);
    count += 2;
    if (i + 50 >= all.length) {
      assert.equal(nextCursor, null);
      break;
    }
    assert.match(nextCursor, /^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/);
    assert.ok(!seen.has(nextCursor) && !registered.has(nextCursor));
    seen.add(nextCursor);
    assert.deepEqual(await request(products + "?limit=49&cursor=" + nextCursor, "GET"), {
      status: 400, type: "application/json; charset=utf-8",
      body: { error: "分頁位置無效，請重新開啟產品目錄。" },
    });
    count++;
    cursor = nextCursor;
  }
  assert.equal(count, 3 * Math.ceil(all.length / 50) - 1);
  return count;
}
