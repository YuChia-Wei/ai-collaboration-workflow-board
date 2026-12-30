import { realpathSync, statSync } from "node:fs";
import { relative, resolve } from "node:path";
import { parseArgs } from "node:util";

// The native realpath binding can report EISDIR for regular files on a Windows RAM drive.
// Resolve links in Node at test startup and still reject aliases of the same adapter.
export function distinctExecutables(...paths) {
  const seen = [];
  return paths.map(path => {
    const file = realpathSync(path);
    const { dev, ino } = validateFile(file);
    if (seen.some(entry => !relative(entry.file, file) ||
      (ino !== 0n && entry.ino === ino && entry.dev === dev)))
      throw new Error("Use distinct executables");
    seen.push({ file, dev, ino });
    return file;
  });
}

function validateFile(file) {
  const info = statSync(file, { bigint: true });
  if (!info.isFile()) throw new Error("Expected an executable file");
  return info;
}

// No implicit fallback when the caller asks for a particular build.
export function resolveApi(args, env) {
  if (env.npm_config_api !== undefined)
    throw new Error("npm consumed --api. Run the Node test script directly with --api <executable>.");
  const { values } = parseArgs({ args, options: { api: { type: "string", multiple: true } } });
  if (values.api === undefined) return undefined;
  if (values.api.length !== 1 || !values.api[0].trim()) throw new Error("Supply one --api <executable>.");
  return resolve(values.api[0]);
}

export function selectedApi() {
  const executable = resolveApi(process.argv.slice(2), process.env);
  console.log("API target:", executable ?? "WorkflowBoard.WebApi (.NET Debug)");
  return executable;
}
