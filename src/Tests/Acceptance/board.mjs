import { resolve } from "node:path";
import { startBoard as launch } from "../../Tooling/Local/run.mjs";
import { selectedApi } from "../Conformance/api-target.mjs";

// Bind once per script so a restart cannot accidentally switch implementations.
const apiExecutable = selectedApi();

export function startBoard({ database, ...options }) {
  return launch({ ...options, database: resolve(database), apiExecutable });
}

export function startReferenceBoard(options) {
  if (apiExecutable) throw new Error("This test requires the .NET reference SQLite schema. Omit --api.");
  return startBoard(options);
}

export function selectedBoard() {
  if (!apiExecutable) throw new Error("This test requires an explicit --api <executable>.");
  return startBoard;
}
