import assert from "node:assert/strict";
import { test } from "node:test";
import { mkdirSync, mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { binaries, msvcEnvironment, notices, plist, verifyTarget } from "./rust-package.mjs";
import supplements from "./notices/sources.json" with { type: "json" };

function givenNativeHeaders() {
  const pe = Buffer.alloc(128);
  pe.write("MZ");
  pe.writeUInt32LE(96, 60);
  pe.write("PE", 96);
  pe.writeUInt16LE(0x8664, 100);
  const elf = Buffer.alloc(128);
  elf.writeUInt32BE(0x7f454c46);
  elf[4] = 2;
  elf[5] = 1;
  elf.writeUInt16LE(62, 18);
  const mach = Buffer.alloc(128);
  mach.writeUInt32LE(0xfeedfacf);
  mach.writeUInt32LE(0x0100000c, 4);
  return new Map([["x86_64-unknown-linux-gnu", elf], ["aarch64-apple-darwin", mach], ["x86_64-pc-windows-msvc", pe]]);
}

function whenTargetIsChecked(target, data) {
  return () => verifyTarget(target, data);
}

function thenOnlyTheMatchingBuildIsAccepted(headers) {
  for (const [target, bytes] of headers) {
    assert.doesNotThrow(whenTargetIsChecked(target, bytes));
    for (const other of headers.keys()) {
      if (other !== target) assert.throws(whenTargetIsChecked(other, bytes), /Unexpected executable/);
    }
    assert.throws(whenTargetIsChecked(target, bytes.subarray(0, 60)), /Unexpected executable/);
    const otherCpu = target.replace(/^x86_64|^aarch64/, cpu => cpu === "aarch64" ? "x86_64" : "aarch64");
    assert.throws(whenTargetIsChecked(otherCpu, bytes), /Unexpected executable/);
  }
}

test("A cached binary for another OS or CPU cannot become the desktop package", () => {
  const headers = givenNativeHeaders();
  thenOnlyTheMatchingBuildIsAccepted(headers);
});

test("The Windows bundle includes both CLIs and only adds the API on request", () => {
  const windows = "x86_64-pc-windows-msvc";
  assert.deepEqual(binaries(windows), ["board-desktop", "wb-sprint", "wb-workspace"]);
  assert.deepEqual(binaries(windows, true), ["board-desktop", "wb-sprint", "wb-workspace", "board-api"]);
  for (const target of ["x86_64-unknown-linux-gnu", "aarch64-apple-darwin"]) {
    assert.deepEqual(binaries(target), ["board-desktop"]);
    assert.throws(() => binaries(target, true), /requires a Windows target/);
  }
});

function thenMacIdentityIsSeparate(xml) {
  assert.match(xml, /<key>CFBundleExecutable<\/key><string>board-desktop<\/string>/);
  assert.match(xml, /<key>CFBundleIdentifier<\/key><string>io\.github\.yuchia-wei\.workflowboard\.rust-desktop<\/string>/);
  assert.equal(xml.match(/<string>0\.1\.0<\/string>/g)?.length, 2);
}

test("MSVC test packages keep existing target flags, remap private paths and link the VC runtime statically", () => {
  const env = { CARGO_HOME: "F:\\cargo store", RUSTFLAGS: "--cfg application" };
  const result = msvcEnvironment({ workspace_root: "C:\\source path", target_directory: "F:\\artifacts" }, env);
  const flags = result.CARGO_ENCODED_RUSTFLAGS.split("\x1f");
  assert.deepEqual(flags.slice(0, 2), ["--cfg", "application"]);
  assert.ok(flags.includes("-Ctarget-feature=+crt-static"));
  assert.ok(flags.includes("--remap-path-prefix=C:/source path=src"));
  assert.ok(flags.includes("--remap-path-prefix=F:\\cargo store=cargo"));
  assert.equal(env.CARGO_ENCODED_RUSTFLAGS, undefined);
});

test("The Mac bundle has its own identity and a numeric version", () => {
  const metadata = plist("0.1.0");
  thenMacIdentityIsSeparate(metadata);
  assert.throws(() => plist("0.1.0-beta"));
});

function crate(t, name, version, revision) {
  const dir = mkdtempSync(join(tmpdir(), "notice-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  if (revision) writeFileSync(join(dir, ".cargo_vcs_info.json"), JSON.stringify({ git: { sha1: revision } }));
  return { name, version, id: name + "@" + version, manifest_path: join(dir, "Cargo.toml") };
}

test("supplements a release only from the matching upstream revision and includes derived work", t => {
  const commit = "44cdd653e2317d300fb8a6c9c36b03f23991e803";
  const packages = [crate(t, "egui", "0.33.3", commit),
    crate(t, "accesskit", "0.21.1", "0b6901a8c8e6fb1cb5a2dc7c19dc7bee1cc5ad09")];
  const report = notices(packages);
  assert.deepEqual(report.missing, []);
  assert.ok(report.text.includes("https://github.com/emilk/egui/blob/" + commit + "/LICENSE-MIT"));
  assert.match(report.text, /Emil Ernerfeldt/);
  assert.match(report.text, /Board TC Regular/);
  assert.match(report.text, /SIL OPEN FONT LICENSE Version 1\.1/);
  assert.match(report.text, /The Chromium Authors/);
  assert.match(report.text, /Redistribution and use in source and binary forms/);
  for (const other of [crate(t, "egui", "0.34.0", commit), crate(t, "egui", "0.33.3"),
    crate(t, "egui", "0.33.3", "0".repeat(40))]) {
    const stale = notices([other]);
    assert.deepEqual(stale.missing, ["egui " + other.version]);
    assert.doesNotMatch(stale.text, /Emil Ernerfeldt/);
  }
});

test("collects prefix-style licenses and keeps incomplete SDK notices under review", t => {
  const pkg = crate(t, "yaml-rust2", "0.11.1");
  writeFileSync(join(pkg.manifest_path, "../MIT-LICENSE"), "First text");
  writeFileSync(join(pkg.manifest_path, "../Apache-LICENSE"), "Second text");
  const mac = crate(t, "objc2", "0.6.5", "d7d2fa23ceaa5e6096c923b081040e5d81b3b9df");
  const report = notices([pkg, mac]);
  assert.deepEqual(report.missing, ["objc2 0.6.5"]);
  assert.match(report.text, /First text/);
  assert.match(report.text, /Second text/);
  assert.match(report.text, /Apple SDKs/);
});

test("all checked-in supplements match their declared Git blobs even on a different host OS", t => {
  const seen = new Set();
  for (const source of supplements) {
    for (const [revision, names] of Object.entries(source.revisions)) {
      for (const entry of names) {
        assert.ok(!seen.has(entry), entry);
        seen.add(entry);
        const [name, version] = entry.split(" ");
        const pkg = crate(t, name, version, revision);
        if (name === "epaint_default_fonts") {
          const fonts = join(pkg.manifest_path, "../fonts");
          mkdirSync(fonts);
          writeFileSync(join(fonts, "OFL.txt"), "Sample font license");
        }
        const result = notices([pkg]);
        if (name === "epaint_default_fonts") assert.match(result.text, /Sample font license/);
        assert.deepEqual(result.missing, source.review ? [entry] : []);
        for (const file of source.documents) {
          assert.ok(result.text.includes("https://github.com/" + source.project + "/blob/" + revision + "/" + file.path));
        }
      }
    }
  }
  assert.ok(seen.size > 0);
});
