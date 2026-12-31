import assert from "node:assert/strict";

// A JSON number in extensions belongs to the operation payload. Send literal
// tokens so even the test client cannot round an identifier or change 1.00 to 1.
function givenRecord(id, repo) {
  return {
    service_contract_version: "framework-board/1",
    workflow_id: "record-" + id, operation_id: "record-op-" + id, type: "create_workflow",
    expected_revision: 0, payload: {
      title: "晚班", goal: "核對時段", authorized_scope: "門診", workflow_kind: "audit",
      owner_skill: "ops", next_step: "排定工作", next_owner: "ops", extensions: { reading: "token" },
      source: repo === undefined ? {} : { repo },
    },
  };
}

export async function personalCommands(send, product) {
  const path = product.path + "/records/human";
  let id = 0;
  function whenSubmitting(record, token, label) {
    return send(path + "/commands", "POST", JSON.stringify(record).replace('"token"', token), { label });
  }
  for (const number of ["0", "1", "-0", "-0.0", "-1.0", "1.00", "1e2", "4.50E+02", "9007199254740993",
    "18446744073709551615", "18446744073709551616", "18446744073709551617", "1.234567890123456789",
    "0.00000001", "1e-8", "1e18", "100000000000000000000000000000000000", "2e308"]) {
    const cmd = givenRecord(++id);
    const receipt = await whenSubmitting(cmd, number, "reading " + number);
    assert.equal(receipt.accepted, true);
    assert.equal(receipt.revision, 1);
    assert.match(receipt.payload_hash, /^[a-f0-9]{64}$/);
  }
  const withMarker = await whenSubmitting(givenRecord(++id), '{"$serde_json::private::RawValue":"one","n":1.00}', "ordinary user key");
  assert.equal(withMarker.accepted, true);
  for (const [a,b] of [["18446744073709551616", "18446744073709551617"], ["1.00", "1"], ["-0", "0"], ["1e2", "1e+2"]]) {
    const cmd = givenRecord(++id);
    const receipt = await whenSubmitting(cmd, a, "original " + a);
    assert.equal(receipt.accepted, true);
    const conflict = await whenSubmitting(cmd, b, "reuse " + b);
    assert.equal(conflict.error, "idempotency_payload_mismatch");
    assert.deepEqual(await send(path + "/operations/" + cmd.operation_id), receipt);
    assert.deepEqual(await whenSubmitting(cmd, a, "replay " + a), receipt);
  }
  for (const revision of ["-0", "0.0", "1", "2147483647", "2147483648", "-1"]) {
    const request = JSON.stringify(givenRecord(++id)).replace('"expected_revision":0', '"expected_revision":' + revision);
    await send(path + "/commands", "POST", request, { label: "record revision " + revision });
  }
  for (const repo of ["foo", "https://", "https:visit", "https:////example.org", "https://user@example.org",
    "https://example.org/clinic", "https://例子.tw", "https://example:abc/", " https://clinic.test/ "]) {
    await whenSubmitting(givenRecord(++id, repo), "0", "record source " + repo);
  }
}

// Each title is unique. Check that human workflows and versioned collaboration
// queries agree on substring semantics, while returning their original titles.
export async function ordinalSearch(send, product) {
  const pairs = [
    ["A", "a", true], ["É", "é", true], ["İ", "i", false], ["ı", "I", false],
    ["ſ", "S", false], ["K", "K", false], ["ß", "ẞ", false], ["Σ", "ς", true],
    ["σ", "ς", true], ["一Σ", "一ς", true], ["Œ", "œ", true], ["sσ", "SΣ", true],
    ["ａ", "Ａ", true], ["Ⅰ", "ⅰ", true], ["ﬀ", "FF", false], ["😀", "😀", true],
    ["𐐀", "𐐨", true], ["ΣΕΛΊΔΑ", "σελίδα", true], ["δις", "ΔΙΣ", true], ["Å", "Å", false],
    ["診間", "診間", true],
  ];
  for (const [i,[a,b,matches]] of pairs.entries()) {
    const prefix = "slot-" + i + "_";
    const title = "門診 " + prefix + a;
    const record = givenRecord("case-" + i);
    record.payload.title = title;
    const request = "case-" + i;
    const personal = product.path + "/records/human";
    assert.equal((await send(personal + "/commands", "POST", record)).accepted, true);
    const created = await send(product.path + "/workflows/" + request + "/operations/add-" + request, "PUT",
      { type: "workflow.create", title, goal: "識別標題", expectedRevision: 0, pbis: [] });
    assert.equal(created.revision, 1);
    const expected = matches ? [title] : [];
    const q = prefix + b;
    const list = await send(personal + "/workflows?q=" + encodeURIComponent(q));
    assert.equal(list.total, expected.length);
    assert.deepEqual(list.workflows.map(row => row.title), expected);
    const found = await send("/api/local/collaboration/queries", "POST", {
      service_contract_version: "workflow-board/collaboration/2", schema_version: "2.0",
      query: "workflow.find", payload: { ...product.reference, q, limit: 10, cursor: null },
    }, { label: "workflow.find " + q });
    assert.deepEqual(found.items.map(row => row.title), expected);
  }
}

export async function recordPages(send, product) {
  const base = product.path + "/records/human";
  const link = "https://clinic.example/Shift?id=3&filter=Left";
  for (let i = 0; i < 6; ++i) {
    const cmd = givenRecord("linked-" + i);
    cmd.payload.work_items = [{ url: i === 2 ? link.toLowerCase() : link }];
    cmd.payload.title = "聯絡門診";
    const reply = await send(base + "/commands", "POST", cmd);
    assert.equal(reply.accepted, true);
  }
  const linkQuery = new URLSearchParams({ external_link: link, status: "pending", q: "聯絡" });
  const page = await send(base + "/workflows?" + linkQuery + "&limit=2&offset=1");
  assert.equal(page.total, 5);
  assert.equal(page.offset, 1);
  assert.deepEqual(page.workflows.map(row => row.id), ["record-linked-1","record-linked-3"]);
  for (const row of page.workflows) {
    assert.equal(row.document_count, 0);
    assert.ok(!("documents" in row));
    assert.ok(!("extensions" in row));
  }
  const other = await send(base + "/workflows?external_link=" + encodeURIComponent(link.toLowerCase()));
  assert.deepEqual(other.workflows.map(row => row.id), ["record-linked-2"]);
  const first = await send(base + "/workflows");
  assert.equal(first.workflows.length, 30);
  assert.ok(first.total > 30);
  const last = await send(base + "/workflows?offset=30&limit=100");
  assert.equal(first.total, last.total);
  const ids = [...first.workflows,...last.workflows].map(row => row.id);
  assert.equal(ids.length, first.total);
  assert.equal(new Set(ids).size, ids.length);
  assert.deepEqual(ids, ids.toSorted());
}
