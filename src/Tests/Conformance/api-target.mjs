import { resolve } from "node:path";
import { parseArgs } from "node:util";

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
