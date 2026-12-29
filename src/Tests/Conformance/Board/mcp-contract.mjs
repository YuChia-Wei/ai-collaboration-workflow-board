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
  return count;
}
