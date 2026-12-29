import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { test } from "node:test";
import { crc32, inflateRawSync } from "node:zlib";
import { archive } from "./zip.mjs";

function givenMacBundle(t) {
  const parent = resolve(tmpdir());
  const root = mkdtempSync(join(parent, "board-zip-"));
  t.after(() => {
    assert.equal(dirname(root), parent);
    rmSync(root, { recursive: true, force: true });
  });
  const folder = join(root, "Workflow Board.app");
  const bin = join(folder, "Contents", "MacOS");
  const executable = join(bin, "WorkflowBoard.Desktop");
  mkdirSync(bin, { recursive: true });
  writeFileSync(executable, "application");
  writeFileSync(join(bin, "範例.txt"), "預約");
  return { folder, executable, output: join(root, "app.zip") };
}

function whenPackaged({ folder, executable, output }) {
  const report = archive(folder, output, executable);
  return { report, bytes: readFileSync(output) };
}

function thenContentsAndPermissionsArePreserved({ report, bytes }) {
  const expected = new Map([
    ["Workflow Board.app/Contents/MacOS/WorkflowBoard.Desktop", [0o100755, "application"]],
    ["Workflow Board.app/Contents/MacOS/範例.txt", [0o100644, "預約"]]
  ]);
  assert.equal(report.sha256, createHash("sha256").update(bytes).digest("hex"));
  assert.equal(report.bytes, bytes.length);
  assert.equal(report.files, expected.size);
  const end = bytes.length - 22;
  assert.equal(bytes.readUInt32LE(end), 0x06054b50);
  assert.equal(bytes.readUInt16LE(end + 10), expected.size);
  let cursor = bytes.readUInt32LE(end + 16);
  while (cursor < end) {
    assert.equal(bytes.readUInt32LE(cursor), 0x02014b50);
    assert.equal(bytes[cursor + 5], 3); // Unix permissions
    assert.equal(bytes.readUInt16LE(cursor + 8), 0x0800);
    const size = bytes.readUInt16LE(cursor + 28);
    const name = bytes.toString("utf8", cursor + 46, cursor + 46 + size);
    assert.ok(expected.has(name), name);
    const [mode, text] = expected.get(name);
    assert.equal(bytes.readUInt16LE(cursor + 40), mode);
    const local = bytes.readUInt32LE(cursor + 42);
    assert.equal(bytes.readUInt32LE(local), 0x04034b50);
    assert.equal(bytes.toString("utf8", local + 30, local + 30 + size), name);
    const offset = local + 30 + size;
    const data = inflateRawSync(bytes.subarray(offset, offset + bytes.readUInt32LE(cursor + 20)));
    assert.equal(data.toString(), text);
    assert.equal(bytes.readUInt32LE(cursor + 16), crc32(data));
    expected.delete(name);
    cursor += 46 + size;
  }
  assert.equal(cursor, end);
  assert.equal(expected.size, 0);
}

test("A Mac bundle keeps the executable bit, UTF-8 paths and the original file bytes", t => {
  const bundle = givenMacBundle(t);
  const actual = whenPackaged(bundle);
  thenContentsAndPermissionsArePreserved(actual);
});

test("Native debug symbols are left in the publish directory and excluded from the ZIP", t => {
  const bundle = givenMacBundle(t);
  const symbols = join(dirname(bundle.executable), "libSkiaSharp.pdb");
  writeFileSync(symbols, "symbols");
  thenContentsAndPermissionsArePreserved(whenPackaged(bundle));
  assert.equal(readFileSync(symbols, "utf8"), "symbols");
});

test("Packaging cannot overwrite a previous archive", t => {
  const bundle = givenMacBundle(t);
  const previous = whenPackaged(bundle);
  writeFileSync(bundle.executable, "revised");
  assert.throws(() => whenPackaged(bundle), { code: "EEXIST" });
  assert.deepEqual(readFileSync(bundle.output), previous.bytes);
});
