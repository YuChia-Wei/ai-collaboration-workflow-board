import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";

const accept = { Accept: "application/json, text/event-stream", "MCP-Protocol-Version": "2025-11-25" };

function reply({ status, type, body }, id) {
  assert.equal(status, 200);
  if (type?.startsWith("text/event-stream")) {
    const events = body.split(/\r?\n/).filter(line => line.startsWith("data:") && line.slice(5).trim());
    assert.equal(events.length, 1);
    body = JSON.parse(events[0].slice(5));
  } else {
    assert.match(type, /^application\/json\b/);
  }
  assert.equal(body.jsonrpc, "2.0");
  assert.equal(body.id, id);
  return body;
}

export async function mcpDiscovery(hosts) {
  let count = 0;
  async function rpc(group, method, params) {
    const id = ++count;
    const value = { jsonrpc: "2.0", method, params, id };
    const path = group === null ? "/mcp" : "/Mcp?group=" + encodeURIComponent(group);
    const results = await Promise.all(hosts.map(async request => {
      const message = reply(await request(path, "POST", value, accept), id);
      assert.deepEqual(Object.keys(message).sort(), ["id", "jsonrpc", "result"]);
      return message.result;
    }));
    assert.deepEqual(results[1], results[0], String(group) + " " + method + " " + (params.name ?? ""));
    return results[0];
  }

  for (const [group, expected] of [[null, 69], ["collaboration", 32], ["source", 11], ["product", 26],
    ["backlog", 11], ["planning", 4], ["delivery", 11], ["DELIVERY", 0], ["unknown", 0]]) {
    const { tools } = await rpc(group, "tools/list", {});
    assert.equal(tools.length, expected);
    assert.equal(new Set(tools.map(item => item.name)).size, expected);
  }

  // Typed clients can submit an explicit null for delivery payloads. The schema
  // of the compatible API permits this form but the operation must reject it.
  for (const op of ["environment", "policy", "applicability", "draft", "record", "attempt", "observe"]) {
    const result = await rpc("delivery", "tools/call", {
      name: "board_delivery_" + op,
      arguments: { project_id: randomUUID(), operation_id: randomUUID(), expected_revision: 0, payload: null },
    });
    assert.equal(result.isError, true);
    assert.equal(result.structuredContent.error, "invalid_json");
    assert.deepEqual(JSON.parse(result.content[0].text), result.structuredContent);
  }
  assert.equal(count, 9 + 7);
  const productCases = await productFailures(rpc);
  assert.equal(count, 9 + 7 + productCases);
  return count;
}

// A non-existent product makes the precedence of argument binding, command
// checks and lookups observable without depending on either SQLite schema.
async function productFailures(rpc) {
  let checked = 0;
  async function rejected(name, args, error) {
    const result = await rpc("product", "tools/call", { name: "board_" + name, arguments: args });
    assert.equal(result.isError, true, name);
    const missing = ["project_not_found", "product_not_found", "operation_unknown"].includes(error);
    assert.deepEqual(result.structuredContent, { error, category: missing ? "not_found" : "invalid", details: {} });
    assert.deepEqual(JSON.parse(result.content[0].text), result.structuredContent);
    checked++;
  }

  const nil = "00000000-0000-0000-0000-000000000000";
  const project_id = randomUUID(), item_id = randomUUID();
  const card = { source: "native", item_id, source_version: "1" };
  const link = { project_id, workflow_id: "missing", operation_id: "select", pbis: [card], expected_revision: 1 };
  const create = { ...link, pbis: [], title: "門診", goal: "核對", expected_revision: 0 };
  const commands = [["workflow_create_with_pbis", create], ["workflow_link", link], ["workflow_unlink", link]];
  for (const id of [project_id, nil]) {
    for (const name of ["backlog_read", "planning_read", "delivery_read", "delivery_milestones"]) {
      await rejected(name, { project_id: id }, "product_not_found");
    }
    await rejected("delivery_item", { project_id: id, item_id }, "product_not_found");
    for (const name of ["backlog_operation_get", "delivery_operation_get"]) {
      await rejected(name, { project_id: id, operation_id: randomUUID() }, "operation_unknown");
    }
    for (const [name, args] of commands) await rejected(name, { ...args, project_id: id }, "project_not_found");
  }

  for (const field of ["recipient", "environment"]) {
    for (const value of [false, [], 1]) {
      await rejected("delivery_milestones", { project_id, [field]: value }, "invalid_json");
      await rejected("delivery_item", { project_id, item_id, [field]: value }, "invalid_json");
    }
  }

  for (const [name, args] of commands) {
    for (const pbis of [undefined, null, false, {}, 1, ""]) await rejected(name, { ...args, pbis }, "invalid_json");
    for (const pbis of [[null], [{}], [{ ...card, item_id: 7 }]]) await rejected(name, { ...args, pbis }, "invalid_pbi");
    await rejected(name, { ...args, pbis: Array(31).fill(card) }, "invalid_command");
    await rejected(name, { ...args, expected_revision: -1 }, "invalid_command");
    for (const expected_revision of [2147483648, Number.MAX_SAFE_INTEGER]) {
      await rejected(name, { ...args, expected_revision }, args === create ? "invalid_command" : "project_not_found");
    }
    await rejected(name, { ...args, pbis: [] }, args === create ? "project_not_found" : "invalid_command");
    for (const field of ["title", "goal"]) {
      if (args === create) {
        for (const value of [undefined, null, " "]) await rejected(name, { ...args, [field]: value }, "invalid_command");
        for (const value of [false, [], 1]) await rejected(name, { ...args, [field]: value }, "invalid_json");
      } else {
        await rejected(name, { ...args, [field]: null }, "invalid_json");
      }
    }
  }
  assert.equal(checked, 20 + 12 + 3 * 14 + 12 + 4);
  return checked;
}
