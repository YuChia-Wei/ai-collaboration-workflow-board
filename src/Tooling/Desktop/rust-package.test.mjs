import assert from "node:assert/strict";
import { test } from "node:test";
import { plist, verifyTarget } from "./rust-package.mjs";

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

function thenMacIdentityIsSeparate(xml) {
  assert.match(xml, /<key>CFBundleExecutable<\/key><string>board-desktop<\/string>/);
  assert.match(xml, /<key>CFBundleIdentifier<\/key><string>io\.github\.yuchia-wei\.workflowboard\.rust-desktop<\/string>/);
  assert.equal(xml.match(/<string>0\.1\.0<\/string>/g)?.length, 2);
}

test("The Mac bundle has its own identity and a numeric version", () => {
  const metadata = plist("0.1.0");
  thenMacIdentityIsSeparate(metadata);
  assert.throws(() => plist("0.1.0-beta"));
});
