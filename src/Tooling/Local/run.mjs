import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { dirname, isAbsolute } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath, pathToFileURL } from "node:url";

// Launch each service directly so shutdown releases its listener and database handles.
function launch(folder, command, args, env, signal, attach) {
  const external = isAbsolute(folder);
  const child = spawn(
    command,
    args,
    {
      cwd: external ? folder : fileURLToPath(new URL(`../../${folder}/`, import.meta.url)),
      env: { ...process.env, ...env },
      windowsHide: true,
      stdio: [attach ? "pipe" : "ignore", "pipe", "inherit"],
    },
  );
  const stop = () => {
    child.kill();
    if (!external) return;
    const force = setTimeout(() => child.kill("SIGKILL"), 5000);
    force.unref();
    child.once("close", () => clearTimeout(force));
  };
  signal.addEventListener("abort", stop, { once: true });
  if (signal.aborted) stop();
  const exited = new Promise((resolve, reject) => {
    child.once("error", reject);
    child.once("close", (code) => {
      signal.removeEventListener("abort", stop);
      resolve(code);
    });
  });
  const lines = createInterface({ input: child.stdout });
  let timeout;
  const ready = new Promise((resolve, reject) => {
    if (external) timeout = setTimeout(() => reject(new Error(`${command} did not announce a loopback port within 30s`)), 30000);
    lines.on("line", (line) => {
      const match = /Now listening on: http:\/\/127\.0\.0\.1:(\d{1,5})\s*$/.exec(line)
        ?? (external ? /^BOARD_TEST_URL=http:\/\/127\.0\.0\.1:(\d{1,5})\s*$/.exec(line) : null);
      if (match && Number(match[1]) > 0 && Number(match[1]) <= 65535)
        resolve("http://127.0.0.1:" + match[1]);
    });
  });
  const address = Promise.race([
    ready,
    exited.then((code) => {
      throw new Error(`${folder} exited before listening (exit ${code}).`);
    }),
  ]).finally(() => clearTimeout(timeout));
  return { address, exited, pid: child.pid, monitor: attach?.(child, lines) };
}

function dotnetHost(folder, assembly, port, env, signal, { configuration, probe }) {
  return launch(folder, "dotnet",
    [`bin/${configuration}/net10.0/${assembly}.dll`, "--urls", `http://127.0.0.1:${port}`],
    { ...env, ...probe?.env }, signal, probe?.attach);
}

// Test callers may supply a standalone backend. Keep the same listener, credential
// and storage inputs whether the test uses the API directly or through YARP.
export function launchApi({ apiExecutable, database, env, signal, configuration = "Debug", probe }) {
  const settings = database ? { ...env, Board__Database: database } : env;
  if (apiExecutable !== undefined) {
    if (!isAbsolute(apiExecutable) || !database || !isAbsolute(database) || probe)
      throw new Error("A standalone test API requires an absolute executable, isolated storage and no .NET probe.");
    return launch(dirname(apiExecutable), apiExecutable, ["--urls", "http://127.0.0.1:0"], settings, signal);
  }
  return dotnetHost("Board/Presentation/WorkflowBoard.WebApi", "WorkflowBoard.WebApi", 0,
    settings, signal, { configuration, probe });
}

export async function startBoard({
  port = 5180,
  database,
  shutdown = new AbortController(),
  configuration = "Debug",
  probe,
  apiExecutable,
} = {}) {
  const host = { configuration, probe };
  const env = {
    Board__GatewayKey: randomBytes(32).toString("hex"),
    Logging__LogLevel__Default:
      process.env.Logging__LogLevel__Default ?? "Warning",
    "Logging__LogLevel__Microsoft.Hosting.Lifetime": "Information",
  };
  const services = [];
  async function stop() {
    shutdown.abort();
    await Promise.allSettled(services.map((service) => service.exited));
  }
  try {
    const board = launchApi({ apiExecutable, database, env, signal: shutdown.signal, configuration, probe });
    services.push(board);
    const backend = await board.address;
    const web = launch("Frontend/Web", process.execPath, ["serve.mjs"], { PORT: "0" }, shutdown.signal);
    services.push(web);
    const frontend = await web.address;
    const gateway = dotnetHost(
      "Gateway/WorkflowBoard.Gateway",
      "WorkflowBoard.Gateway",
      port,
      { ...env, Board__BackendAddress: backend, Board__FrontendAddress: frontend },
      shutdown.signal,
      host,
    );
    services.push(gateway);
    const url = await gateway.address;
    return {
      url,
      backend,
      frontend,
      pids: { api: board.pid, gateway: gateway.pid },
      monitors: { api: board.monitor, gateway: gateway.monitor },
      stop,
      exited: Promise.race(services.map((service) => service.exited)),
    };
  } catch (error) {
    await stop();
    throw error;
  }
}

if (
  process.argv[1] &&
  pathToFileURL(process.argv[1]).href === import.meta.url
) {
  const shutdown = new AbortController();
  process.once("SIGINT", () => shutdown.abort());
  process.once("SIGTERM", () => shutdown.abort());
  const board = await startBoard({ shutdown });
  try {
    console.log("Workflow Board:", board.url);
    await board.exited;
    if (!shutdown.signal.aborted)
      throw new Error("A Board service exited unexpectedly.");
  } finally {
    await board.stop();
  }
}
