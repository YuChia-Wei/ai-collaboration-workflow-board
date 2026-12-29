// Independent processes and files, identical requests. No Gateway, browser or schema knowledge.
import assert from "node:assert/strict";
import examples from "../../../BC-Contracts/Collaboration/examples.json" with { type: "json" };
import { randomBytes, randomUUID } from "node:crypto";
import { mkdtemp, realpath, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { ordinalSearch, personalCommands, recordPages } from "../LocalRecords/commands.mjs";
import { directoryPages, routeValues } from "./route-values.mjs";
import { queryParameters } from "./query-parameters.mjs";
import { mcpTransport } from "./mcp-transport.mjs";
import { mcpDiscovery } from "./mcp-contract.mjs";
import { operationShapes } from "./operation-shapes.mjs";
import { launchApi } from "../../../Tooling/Local/run.mjs";
import { commands, createWorkflow, products, seed } from "../../Performance/fixture.mjs";
import { workloads } from "../../Performance/workloads.mjs";

const { values } = parseArgs({ options: {
  api: { type: "string", multiple: true }, reference: { type: "string", multiple: true },
} });
assert.equal(process.env.npm_config_api, undefined, "Use node directly");
async function selected(key) {
  const paths = values[key];
  assert.ok(paths?.length === 1 && paths[0].trim(), "Supply one --" + key + " executable");
  return realpath(paths[0]);
}
const reference = await selected("reference");
const target = await selected("api");
assert.notEqual(reference, target);
for (const name of Object.keys(process.env)) if (/^Board__/i.test(name)) delete process.env[name];
const folder = await mkdtemp(join(tmpdir(), "board-contract-"));
const hosts = [];
const began = Date.now();
const failures = [];
let requests = 0;

async function start(apiExecutable, file) {
  const ctrl = new AbortController();
  const key = randomBytes(32).toString("hex");
  const api = launchApi({ apiExecutable, database: join(folder, file), signal: ctrl.signal, env: {
    Board__GatewayKey: key, Board__Access: "Planner", Board__ContainerNetwork: "false",
    Logging__LogLevel__Default: "Warning", "Logging__LogLevel__Microsoft.Hosting.Lifetime": "Information",
  } });
  hosts.push({ ctrl, api });
  const url = await api.address;
  async function request(path, method, value, headers) {
    const response = await fetch(url + path, {
      method, redirect: "error", signal: AbortSignal.timeout(10000),
      headers: { "X-Board-Gateway-Key": key, ...value !== undefined && { "Content-Type": "application/json" }, ...headers },
      body: typeof value === "string" ? value : JSON.stringify(value),
    });
    const text = await response.text();
    const type = response.headers.get("Content-Type");
    const body = type?.startsWith("application/json") && text ? JSON.parse(text) : text;
    return { status: response.status, type, body };
  }
  return { url, key, request };
}

// Only server-generated timestamps may differ. A supplied observation is part of the payload.
// Check both clocks before comparing the rest, including every field name and array element.
function compare(expected, actual, field = "") {
  if (expected === actual) return;
  if (["at", "updatedAt", "created_at", "updated_at", "observed_at", "recorded_at", "accepted_at"].includes(field)
    && typeof expected === "string" && typeof actual === "string" && Date.parse(expected) >= began - 1000) {
    for (const stamp of [expected, actual]) {
      assert.match(stamp, /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d{1,7})?(?:Z|\+00:00)$/);
      assert.ok(Date.parse(stamp) >= began - 1000 && Date.parse(stamp) <= Date.now() + 1000, stamp);
    }
    return;
  }
  if (expected && actual && typeof expected === "object" && typeof actual === "object") {
    assert.equal(Array.isArray(actual), Array.isArray(expected));
    assert.deepEqual(Object.keys(actual).sort(), Object.keys(expected).sort(), field);
    for (const key of Object.keys(expected)) compare(expected[key], actual[key], key);
    return;
  }
  assert.deepEqual(actual, expected, field + " expected " + JSON.stringify(expected) + ", got " + JSON.stringify(actual));
}

async function projection(send) {
  const directory = await seed(send);
  const cases = workloads(directory, send);
  // The concurrent rename has two possible winners. Its paired decisions are tested by PF-07.
  for (const name of ["home", "search", "delivery", "record", "link", "replay"]) {
    const scenario = cases[name];
    await scenario.check(await scenario.run(send, 0), 0);
  }
  for (const suffix of ["", "/backlog", "/delivery", "/catalog", "/records/human/workflows",
    "/records/human/events", "/workflows", "/planning", "/overview"]) {
    await send(directory[0].path + suffix);
  }
  return { product: directory[0], other: directory.at(-1) };
}

async function activeAndCancelled(send, product) {
  // Keep this scenario apart from the ordinal search, which also creates
  // workflows. The fixture already has an active linked workflow.
  assert.equal((await createWorkflow(send, product, "visit-0")).revision, 1);
  // Plain collaboration work has no link history or pbis field in storage.
  async function apply(name, id, revision) {
    const template = examples.find(x => x.id === name).value;
    const operation_id = randomUUID();
    const receipt = await send(commands, "POST", { ...template, operation_id, expected_revision: revision,
      workflow_ref: { ...product.reference, record_kind: "collaboration", workflow_id: id } });
    assert.equal(receipt.accepted, true, name);
    assert.equal(receipt.operation_id, operation_id);
    assert.equal(receipt.revision, revision + 1);
  }
  await apply("C16", "visits", 3);
  await apply("C01", "audit", 0);
  await apply("C07", "audit", 1);
  await apply("C02", "audit", 2);
  const page = () => send(product.path + "/overview");
  const before = await page();
  assert.equal(before.workflow_count, 3);
  assert.equal(before.can_plan, true);
  assert.deepEqual(before.active_workflows.map(w => [w.workflow_ref.workflow_id, w.pbi_count]),
    [["audit", 0], ["visits", 2]]);
  assert.deepEqual(before.active_workflows[1].pending_decisions, [{ id: "Q1", title: "採用哪個方案" }]);
  await apply("C05", "audit", 3);
  const after = await page();
  assert.equal(after.workflow_count, 3);
  assert.deepEqual(after.active_workflows, before.active_workflows.slice(1));
  const plan = await send(product.path + "/planning");
  assert.deepEqual(plan.workflows.map(w => [w.workflow_id, w.status]),
    [["audit", "cancelled"], ["visit-0", "draft"], ["visits", "active"]]);
  assert.equal(plan.workflows[2].history[0].pbis.length, 2);
  assert.equal(plan.workflows[0].history[0].pbis.length, 0);
  assert.deepEqual(plan.workflows[2].pending_decisions, after.active_workflows[0].pending_decisions);
}

async function boundaries(send) {
  const id = randomUUID(), nil = "00000000-0000-0000-0000-000000000000";
  const path = products + "/" + id;
  const create = () => ({ operationId: randomUUID(), expectedRevision: 0, name: "早診" });
  for (const query of ["?limit=0", "?limit=101", "?limit=-1", "?limit=123abc", "?limit=", "?cursor=bad",
    "?cursor=" + nil, "?cursor=" + randomUUID(), "?limit=1&limit=2", "?limit=-0", "/?LIMIT=0",
    "/bad", "/" + nil, "/" + id, "/" + id + "/operations/bad", "/bad/operations/" + id, "/" + id + "/operations/" + nil]) {
    await send(products + query);
  }
  for (const type of ["workflow.create", "workflow.link", "workflow.unlink"]) {
    const selected = { source: "native", item_id: randomUUID(), source_version: "1" };
    const request = type === "workflow.create"
      ? { type, expectedRevision: 0, title: "確認", goal: "排班", pbis: [] }
      : { type, expectedRevision: 1, pbis: [selected] };
    const error = await send(products + "/" + nil + "/workflows/check/operations/select", "PUT", request);
    assert.deepEqual(error, { error: "project_not_found", category: "not_found", details: {} });
  }
  const malformed = [
    ["broken", "{"], ["absent"], ["empty", {}], ["null", null], ["null name", { ...create(), name: null }],
    ["bad id", { ...create(), operationId: "foo" }], ["compact id", { ...create(), operationId: id.replaceAll("-", "") }],
    ["blank", { ...create(), name: "  " }], ["negative", { ...create(), expectedRevision: -1 }],
    ["overflow", { ...create(), expectedRevision: 2147483648 }], ["stale", { ...create(), expectedRevision: 1 }],
    ["nil op", { ...create(), operationId: nil }], ["extra", { ...create(), extra: true }],
    ["web casing", { OperationId: id, Name: "文字", ExpectedRevision: 0 }], ["digits", { ...create(), expectedRevision: "0" }],
    ["missing name", { operationId: randomUUID(), expectedRevision: 0 }], ["fraction", { ...create(), expectedRevision: 0.5 }],
    ["text", create(), { "Content-Type": "text/plain" }],
    ["repeated name", JSON.stringify(create()).replace('{"', '{"name":"前一個","')],
  ];
  for (const [label, body, headers] of malformed) {
    await send(products + "/" + randomUUID(), "PUT", body, { label: "register " + label, headers });
  }
  for (const suffix of ["/name", "/backlog", "/catalog", "/overview", "/planning", "/delivery", "/workflows",
    "/records/human/workflows", "/records/local/workflows", "/delivery/items/" + randomUUID(),
    "/backlog/operations/" + randomUUID()]) await send(path + suffix);
  await send(path, "PUT", create());
  for (const suffix of ["/", "/bad", "/backlog/", "/delivery/", "/catalog/", "/workflows/", "/planning/",
    "/overview/", "/records/human/workflows/", "/name", "/operations/bad"]) await send(path + suffix);
  for (const method of ["HEAD", "POST", "DELETE", "OPTIONS"]) await send(path, method);
  for (const url of ["/api/local/access", products, products + "/bad", "/not-a-route", path + "/backlog"]) {
    await send(url, "GET", undefined, { headers: { Authorization: "Bearer invalid" } });
  }
  for (const endpoint of ["catalog", "backlog", "delivery"]) {
    for (const input of [{}, undefined, null, { type: "bad", expectedRevision: 0, data: {} }, "{"]) {
      await send(path + "/" + endpoint + "/operations/" + randomUUID(), "PUT", input);
    }
  }
  for (const endpoint of [commands, "/api/local/collaboration/queries", "/api/local/source-replica/commands",
    "/api/local/source-replica/queries", path + "/records/human/commands"]) {
    for (const input of [{}, undefined, null, "{"]) await send(endpoint, "POST", input);
  }
}

try {
  const services = [await start(reference, "reference.sqlite"), await start(target, "api.sqlite")];
  const pair = services.map(service => service.request);
  const registered = new Map();
  async function send(path, method = "GET", value, { headers, label } = {}) {
    const [expected, actual] = await Promise.all(pair.map(request => request(path, method, value, headers)));
    requests++;
    if (method === "PUT" && expected.body?.accepted && expected.body.product?.id) {
      registered.set(expected.body.product.id, expected.body.product);
    }
    try {
      assert.equal(actual.status, expected.status);
      compare(expected.body, actual.body);
      assert.equal(actual.type, expected.type);
    } catch (error) {
      failures.push((label ?? method + " " + path) + " " + error.message.slice(0, 250));
    }
    return expected.body;
  }
  const { product, other } = await projection(send);
  assert.equal(requests, 243);
  await boundaries(send);
  assert.equal(requests, 346 + 3);
  const beforeRoutes = requests;
  await routeValues(send);
  assert.equal(requests - beforeRoutes, 1 + 15 * 3 + 8 * 3 + 12 * 2 + 13);
  const beforeShapes = requests;
  const cases = await operationShapes(send);
  assert.equal(cases, 279 + 17 * 5 + 1 + 11 + 8 + 6);
  assert.equal(requests - beforeShapes, cases * 5);
  for (const token of ["-0", "-0.0", "0e-0", '"-0"', '"00"', '" 0"']) {
    const path = products + "/" + randomUUID();
    const operationId = randomUUID();
    const input = JSON.stringify({ operationId, expectedRevision: 0, name: '看板 "-0", [-0] 與 \\ -0' })
      .replace(":0,", ":" + token + ",");
    await send(path, "PUT", input, { label: "register " + token });
    await send(path + "/operations/" + operationId);
    await send(path);
  }
  assert.equal(requests - beforeShapes, cases * 5 + 18);
  const beforeQueries = requests;
  await queryParameters(send, product);
  assert.equal(requests - beforeQueries, 4 + 29 * 2 + 2 * 3 * (26 + 4) + 9 + 8 * 2);
  const beforeRecords = requests;
  await personalCommands(send, product);
  assert.equal(requests - beforeRecords, 18 + 1 + 4 * 4 + 6 + 9);
  const beforeSearch = requests;
  await ordinalSearch(send, product);
  assert.equal(requests - beforeSearch, 21 * 4);
  const beforePages = requests;
  await recordPages(send, product);
  assert.equal(requests - beforePages, 6 + 4);
  const beforeSummary = requests;
  await activeAndCancelled(send, other);
  assert.equal(requests - beforeSummary, 9);
  const pages = await Promise.all(pair.map(request => directoryPages(request, registered)));
  assert.deepEqual(pages[0], pages[1]);
  requests += pages[0];
  requests += await mcpDiscovery(pair);
  requests += await mcpTransport(services, product, compare);
  assert.equal(failures.length, 0, failures.length + " divergent responses\n" + failures.slice(0, 15).join("\n"));
  console.log("PASS", requests, "paired HTTP responses, including invalid inputs and full planning projections");
} finally {
  for (const { ctrl, api } of hosts) {
    ctrl.abort();
    await Promise.allSettled([api.exited]);
  }
  await rm(folder, { recursive: true, force: true, maxRetries: 3 });
}
