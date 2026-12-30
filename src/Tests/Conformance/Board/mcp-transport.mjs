// Validate each transport before comparing any results. A stateless discovery
// probe must work without a legacy retry, a session or knowledge of storage.
import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { Client, StreamableHTTPClientTransport } from "@modelcontextprotocol/client";

const modern = "2026-07-28";
const prefix = "io.modelcontextprotocol/";
const meta = { [prefix + "protocolVersion"]: modern, [prefix + "clientCapabilities"]: {} };
const accept = { Accept: "application/json, text/event-stream" };
const ping = { jsonrpc: "2.0", id: "probe", method: "ping" };
const version = { ...accept, "Mcp-Protocol-Version": modern };
const discover = { ...ping, method: "server/discover", params: { _meta: meta } };

function thenIdentity(info, index) {
  assert.deepEqual(Object.keys(info).sort(), ["name", "version"]);
  assert.equal(info.name, index === 0 ? "WorkflowBoard.WebApi" : "workflow-board-rust");
  assert.match(info.version, /^\d+\.\d+\.\d+(?:\.\d+)?$/);
}

async function exchange({ url, key }, path, body, headers, expected) {
  const res = await fetch(url + path, {
    method: "POST", redirect: "error", signal: AbortSignal.timeout(10000),
    headers: { "X-Board-Gateway-Key": key, "Content-Type": "application/json", ...headers },
    body: typeof body === "string" ? body : JSON.stringify(body),
  });
  const raw = await res.text();
  assert.equal(res.status, expected, path + " " + raw.slice(0, 300));
  if (!raw) {
    assert.ok([202, 413, 415, 500].includes(expected));
    assert.equal(res.headers.get("content-type"), null);
    return null;
  }
  if (expected !== 200) {
    assert.equal(res.headers.get("content-type"), "application/json; charset=utf-8");
    return JSON.parse(raw);
  }
  assert.equal(res.headers.get("content-type"), "text/event-stream");
  assert.equal(res.headers.get("cache-control"), "no-cache,no-store");
  assert.equal(res.headers.get("x-accel-buffering"), "no");
  const frame = /^event: message\r?\ndata: ([^\r\n]+)\r?\n\r?\n$/.exec(raw);
  assert.ok(frame);
  return JSON.parse(frame[1]);
}

async function pinnedClient({ url, key }, product) {
  const client = new Client({ name: "board-tests", version: "1.0.0" }, { versionNegotiation: { mode: { pin: modern } } });
  const endpoint = new URL("/mcp?group=backlog", url);
  const called = [];
  const transport = new StreamableHTTPClientTransport(endpoint, {
    fetch(input, init = {}) {
      assert.equal(new URL(input.url ?? input, url).href, endpoint.href);
      const headers = new Headers(init.headers);
      assert.equal(headers.get("mcp-protocol-version"), modern);
      called.push(headers.get("mcp-method"));
      headers.set("X-Board-Gateway-Key", key);
      const timeout = AbortSignal.timeout(10000);
      const signal = init.signal ? AbortSignal.any([timeout, init.signal]) : timeout;
      return fetch(input, { ...init, headers, signal, redirect: "error" });
    },
  });
  try {
    await client.connect(transport);
    const list = await client.listTools();
    assert.equal(list.tools.length, 11);
    const result = await client.callTool({ name: "board_backlog_read", arguments: { project_id: product.id } });
    assert.equal(result.isError, false);
    assert.equal(result.structuredContent.items.length, 8);
    assert.equal(result.structuredContent.items[0].id, product.card);
    assert.deepEqual(JSON.parse(result.content[0].text), result.structuredContent);
    return { tools: list.tools, backlog: result.structuredContent };
  } finally {
    await client.close();
    assert.deepEqual(called, ["server/discover", "tools/list", "tools/call"]);
  }
}

export async function mcpTransport(services, product, compare) {
  let count = 0;
  async function check(expected, request, headers = accept, path = "/mcp") {
    count++;
    const replies = await Promise.all(services.map(s => exchange(s, path, request, headers, expected)));
    for (const [index, reply] of replies.entries()) {
      if (reply === null) continue;
      assert.equal(reply.jsonrpc, "2.0");
      if (expected === 200) assert.equal(reply.id, request.id);
      else assert.ok(reply.error.code < 0);
      const result = reply.result;
      if (result?.serverInfo) {
        thenIdentity(result.serverInfo, index);
        delete result.serverInfo;
      }
      if (result?._meta) {
        thenIdentity(result._meta[prefix + "serverInfo"], index);
        delete result._meta[prefix + "serverInfo"];
      }
    }
    assert.deepEqual(replies[1], replies[0]);
    return replies[0];
  }

  for (const path of ["/mcp", "/MCP/"]) {
    await check(400, {}, accept, path);
    await check(200, ping, accept, path);
  }
  for (const Accept of ["application/json", "text/event-stream", "text/html", ""]) {
    await check(406, ping, { Accept });
  }
  for (const Accept of ["*/*", "application/*, text/*", "APPLICATION/JSON, TEXT/EVENT-STREAM"]) {
    await check(200, ping, { Accept });
  }
  await check(415, ping, { ...accept, "Content-Type": "text/plain" });
  await check(415, "", { ...accept, "Content-Type": "text/plain" });
  await check(200, { ...ping, id: -17 });
  await check(200, { ...ping, id: "" });
  await check(200, ping, { ...accept, "Content-Type": "application/vnd.board+json" });
  for (const input of ["[", '{"id":1,"id":2}', '{"params":{"arguments":{"n":-0}}}', "null", [],
    { jsonrpc: "1.0", method: "ping" }, { jsonrpc: "2.0" }, { jsonrpc: "2.0", id: 4 },
    { ...ping, id: null }, { ...ping, id: false }]) await check(400, input);
  await check(413, '{"params":{"arguments":{' + " ".repeat(300001) + '}}}');
  await check(413, { ...ping, extra: "a".repeat(1048576) });
  await check(400, ping, { ...accept, "Mcp-Session-Id": "old" });
  await check(400, ping, { ...accept, "Mcp-Protocol-Version": "unknown" });
  await check(202, { jsonrpc: "2.0", method: "notifications/initialized" });
  await check(202, { jsonrpc: "2.0", id: 7, result: {} });
  await check(202, { jsonrpc: "2.0", id: 7, error: { code: -32601, message: "Unknown" } });
  for (const method of ["missing", "notifications/initialized", "server/discover"]) {
    const reply = await check(200, { ...ping, method });
    assert.ok(reply.error.code < 0);
  }
  for (const level of ["debug", "info", "verbose"]) {
    await check(200, { ...ping, method: "logging/setLevel", params: { level } });
  }
  for (const params of [null, {}, { name: "board_backlog_read", arguments: [] }]) {
    await check(200, { ...ping, method: "tools/call", params });
  }

  const init = protocolVersion => ({ ...ping, method: "initialize",
    params: { clientInfo: { name: "tester", version: "1" }, capabilities: {}, protocolVersion } });
  for (const v of ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"]) {
    const { result } = await check(200, init(v));
    assert.equal(result.protocolVersion, v);
  }
  for (const params of [{}, [], { protocolVersion: "2025-11-25" },
    { ...init("2025-11-25").params, clientInfo: { name: "missing version" } }]) {
    await check(500, { ...init("2025-11-25"), params });
  }
  await check(400, init("2025-11-25"), { ...accept, "Mcp-Protocol-Version": "2025-03-26" });
  for (const v of [modern, "unknown"]) assert.equal((await check(200, init(v))).error.code, -32022);

  await check(200, { ...ping, method: "tools/list", params: { cursor: 12 } });
  await check(200, { ...ping, params: { _meta: meta } });
  await check(200, { ...ping, method: "logging/setLevel", params: { _meta: meta, level: "warning" } });
  const h = { ...version, "Mcp-Method": discover.method };
  assert.deepEqual((await check(200, discover, h)).result.supportedVersions, [modern]);
  await check(400, discover, version);
  await check(400, discover, { ...h, "Mcp-Method": "not-discover" });
  await check(400, ping, version);
  await check(400, { ...discover, params: { _meta: { [prefix + "protocolVersion"]: modern } } }, h);
  await check(404, { ...ping, params: { _meta: meta } }, { ...version, "Mcp-Method": "ping" });

  // A mismatched header or a notification cannot dispatch a write. Only the
  // final, explicitly addressed request can create this product.
  const id = randomUUID();
  const name = "board_project_create";
  const command = { ...ping, method: "tools/call", params: { _meta: meta, name, arguments: {
    service_contract_version: "workflow-board/collaboration/2", schema_version: "2.0", command: "project.create",
    project_ref: { store_id: "local", namespace: "personal", project_id: id },
    expected_revision: 0, operation_id: "confirm", payload: { name: "Clinic" },
  } } };
  const call = { ...version, "Mcp-Method": command.method, "Mcp-Name": name };
  await check(400, command, { ...version, "Mcp-Method": command.method });
  await check(400, command, { ...call, "Mcp-Name": "board_project_list" });
  await check(202, { ...command, id: undefined }, call);
  const path = "/api/local/products/" + id;
  for (const { request } of services) assert.equal((await request(path, "GET")).status, 404);
  count++;
  for (const [index, service] of services.entries()) {
    const reply = await exchange(service, "/mcp", command, call, 200);
    assert.equal(reply.id, command.id);
    assert.equal(reply.result.resultType, "complete");
    thenIdentity(reply.result._meta[prefix + "serverInfo"], index);
    assert.equal(reply.result.structuredContent.accepted, true);
    assert.deepEqual(JSON.parse(reply.result.content[0].text), reply.result.structuredContent);
    assert.deepEqual((await service.request(path, "GET")).body, { id, name: "Clinic", revision: 1 });
  }
  count += 2;
  const [expected, actual] = await Promise.all(services.map(service => pinnedClient(service, product)));
  compare(expected, actual);
  assert.equal(count + 3, 71);
  return count + 3;
}
