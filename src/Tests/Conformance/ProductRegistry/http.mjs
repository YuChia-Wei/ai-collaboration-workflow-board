import assert from "node:assert/strict";
import history from "./rename-recovery.json" with { type: "json" };

const { target, peers, create, changedName, race, unconfirmed, expected } = history;
const ids = [target, ...peers].sort();

export function registryClient({ url, headers }) {
  return async (path, body, discard = false) => {
    const response = await fetch(url + "/api/local/products" + path, {
      method: body ? "PUT" : "GET",
      headers: body ? { ...headers, "Content-Type": "application/json" } : headers,
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(15000),
      redirect: "error",
    });
    if (discard) {
      await response.body?.cancel();
      assert.equal(response.status, 200, "discard only a successful rename response");
      return;
    }
    return { status: response.status, body: await response.json() };
  };
}

function accepted(id, command, state) {
  return {
    status: 200,
    body: {
      productId: id, operationId: command.operationId, accepted: true,
      revision: state.revision, product: { id, ...state }, error: null,
    },
  };
}

async function thenCatalogMatches(request, state) {
  const items = ids.map(id => ({ id, ...(id === target ? state : expected.created) }));
  assert.deepEqual(await request(""), { status: 200, body: { items, nextCursor: null } });
  for (const product of items)
    assert.deepEqual(await request("/" + product.id), { status: 200, body: product });
}

async function givenSameNameProducts(request) {
  assert.deepEqual(await request(""), { status: 200, body: { items: [], nextCursor: null } });
  const original = accepted(target, create, expected.created);
  assert.deepEqual(await request("/" + target, create), original);
  assert.deepEqual(await request("/" + target, create), original);
  const changed = await request("/" + target, { ...create, name: changedName });
  assert.equal(changed.status, 409);
  assert.equal(changed.body.error, expected.payloadConflict);
  for (const id of peers) {
    assert.deepEqual(await request(`/${id}/operations/${create.operationId}`),
      { status: 404, body: { error: "operation_unknown" } });
    assert.deepEqual(await request("/" + id, create), accepted(id, create, expected.created));
  }
  await thenCatalogMatches(request, expected.created);
}

async function thenPagingAndInvalidRequestsPreserveTheCatalog(request) {
  const absent = "/00000000-0000-4000-8000-000000000009";
  assert.equal((await request(absent)).status, 404);
  for (const name of ["   ", "本".repeat(161)])
    assert.equal((await request(absent, { ...create, operationId: crypto.randomUUID(), name })).status, 400);
  const missing = { ...race[0], operationId: crypto.randomUUID() };
  assert.equal((await request(absent + "/name", missing)).status, 404);
  const refusal = await request(absent + "/operations/" + missing.operationId);
  assert.equal(refusal.status, 200);
  assert.equal(refusal.body.error, "product_not_found");
  const first = await request("?limit=2");
  assert.equal(first.status, 200);
  assert.deepEqual(first.body.items.map(p => p.id), ids.slice(0, 2));
  assert.ok(first.body.nextCursor);
  const cursor = encodeURIComponent(first.body.nextCursor);
  for (const query of ["limit=1&cursor=" + cursor, "limit=0", "limit=101", "cursor=" + crypto.randomUUID()])
    assert.equal((await request("?" + query)).status, 400);
  const last = await request("?limit=2&cursor=" + cursor);
  assert.equal(last.status, 200);
  assert.deepEqual(last.body.items.map(p => p.id), ids.slice(2));
  assert.equal(last.body.nextCursor, null);
  await thenCatalogMatches(request, expected.created);
}

async function whenBothRenamesCompete(request) {
  return Promise.all(race.map(command => request("/" + target + "/name", command)));
}

async function thenOnlyOneNameWins(request, results) {
  assert.deepEqual(results.map(r => r.status).sort(), [200, 409]);
  const winner = results.findIndex(r => r.status === 200);
  const state = { name: race[winner].name, revision: expected.race.revision };
  assert.deepEqual(results[winner], accepted(target, race[winner], state));
  assert.deepEqual(results[1 - winner].body, {
    productId: target, operationId: race[1 - winner].operationId, accepted: false,
    revision: expected.race.revision, product: null, error: expected.race.conflict,
  });
  await thenCatalogMatches(request, state);
}

async function thenReopeningRecoversEveryDecision(request, results) {
  // Look up the unconfirmed operation before attempting any further write.
  const originals = [
    [unconfirmed, accepted(target, unconfirmed, expected.recovered)],
    [create, accepted(target, create, expected.created)],
    ...race.map((command, index) => [command, results[index]]),
  ];
  for (const [command, original] of originals)
    assert.deepEqual(await request(`/${target}/operations/${command.operationId}`), { status: 200, body: original.body });
  for (const id of peers)
    assert.deepEqual(await request(`/${id}/operations/${create.operationId}`), accepted(id, create, expected.created));
  await thenCatalogMatches(request, expected.recovered);
  for (const [command, original] of originals) {
    const endpoint = "/" + target + (command === create ? "" : "/name");
    assert.deepEqual(await request(endpoint, command), original);
    await thenCatalogMatches(request, expected.recovered);
  }
}

// Both the direct API and the browser suite start a fresh server, then genuinely
// stop it and reopen the same data. The caller owns both processes and cleanup.
export async function checkRegistry(start) {
  assert.equal(history.scenario, "product-registry/rename-recovery/v1");
  assert.equal(new Set(ids).size, 3);
  assert.equal(race.length, 2);
  const request = registryClient(await start());
  await givenSameNameProducts(request);
  await thenPagingAndInvalidRequestsPreserveTheCatalog(request);
  console.log("PASS PR-01 same-name products, scoped retries and catalog paging");
  const results = await whenBothRenamesCompete(request);
  await thenOnlyOneNameWins(request, results);
  console.log("PASS PR-02 competing renames advance only the selected product once");
  await request("/" + target + "/name", unconfirmed, true);
  await thenReopeningRecoversEveryDecision(registryClient(await start()), results);
  console.log("PASS PR-03 restart, recover and replay decisions from three revisions");
}

export async function checkReadOnlyRegistry(server) {
  const request = registryClient(server);
  const operationId = crypto.randomUUID();
  const next = { operationId, expectedRevision: expected.recovered.revision, name: changedName };
  for (const command of [unconfirmed, next]) {
    const response = await request("/" + target + "/name", command);
    assert.equal(response.status, 403);
  }
  assert.deepEqual(await request(`/${target}/operations/${operationId}`),
    { status: 404, body: { error: "operation_unknown" } });
  assert.deepEqual(await request(`/${target}/operations/${unconfirmed.operationId}`),
    accepted(target, unconfirmed, expected.recovered));
  await thenCatalogMatches(request, expected.recovered);
  console.log("PASS HTTP read-only access denies new writes and replay without replacing receipts");
}
