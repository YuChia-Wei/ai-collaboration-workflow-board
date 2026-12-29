import { createHash } from "node:crypto";
import { closeSync, openSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { crc32, deflateRawSync } from "node:zlib";

// ZIP32, one file at a time. Record Unix permissions even when dotnet publish ran on Windows.
// PKWARE APPNOTE sections 4.3.7, 4.3.12 and 4.3.16. Only ordinary files enter the archive.
function* files(directory, prefix) {
  const children = readdirSync(directory, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name, "en"));
  for (const child of children) {
    const path = join(directory, child.name);
    const name = prefix + "/" + child.name;
    if (child.isDirectory()) yield* files(path, name);
    else if (child.isFile()) yield { path, name };
    else throw new Error("Unexpected link or special file in published application: " + name);
  }
}

export function archive(directory, destination, executable) {
  const descriptor = openSync(destination, "wx");
  let offset = 0;
  const digest = createHash("sha256");
  const index = [];
  function emit(bytes) {
    if (offset + bytes.length >= 0xffffffff) throw new Error("Desktop package exceeds the ZIP32 size limit.");
    writeFileSync(descriptor, bytes);
    digest.update(bytes);
    offset += bytes.length;
  }

  try {
    for (const entry of files(directory, basename(directory))) {
      // Native graphics packages can ship large PDBs even with DebugSymbols=false.
      if (entry.name.toLowerCase().endsWith(".pdb")) continue;
      if (index.length >= 65534) throw new Error("Too many desktop package files for ZIP32.");
      const name = Buffer.from(entry.name);
      const data = readFileSync(entry.path);
      const compressed = deflateRawSync(data, { level: 6 });
      const local = Buffer.alloc(30);
      local.writeUInt32LE(0x04034b50);
      local.writeUInt16LE(20, 4);
      local.writeUInt16LE(0x0800, 6); // UTF-8 names
      local.writeUInt16LE(8, 8); // DEFLATE
      local.writeUInt16LE(33, 12); // fixed DOS date, 1980-01-01
      local.writeUInt32LE(crc32(data), 14);
      local.writeUInt32LE(compressed.length, 18);
      local.writeUInt32LE(data.length, 22);
      local.writeUInt16LE(name.length, 26);

      const central = Buffer.alloc(46);
      central.writeUInt32LE(0x02014b50);
      central.writeUInt16LE(0x0314, 4); // Unix creator
      local.copy(central, 6, 4);
      const runnable = entry.path === executable || basename(entry.path) === "createdump";
      central.writeUInt32LE((runnable ? 0o100755 : 0o100644) * 65536, 38);
      central.writeUInt32LE(offset, 42);
      index.push(Buffer.concat([central, name]));

      emit(local);
      emit(name);
      emit(compressed);
    }

    const directoryOffset = offset;
    for (const record of index) emit(record);
    const end = Buffer.alloc(22);
    end.writeUInt32LE(0x06054b50);
    end.writeUInt16LE(index.length, 8);
    end.writeUInt16LE(index.length, 10);
    end.writeUInt32LE(offset - directoryOffset, 12);
    end.writeUInt32LE(directoryOffset, 16);
    emit(end);
    return { files: index.length, bytes: offset, sha256: digest.digest("hex") };
  } finally {
    closeSync(descriptor);
  }
}
