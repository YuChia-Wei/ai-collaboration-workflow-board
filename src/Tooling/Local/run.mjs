import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { createInterface } from "node:readline";
import { fileURLToPath, pathToFileURL } from "node:url";

// Launch each service directly so shutdown releases its listener and database handles.
function launch(folder, command, args, env, signal, attach) {
  const child = spawn(
    command,
    args,
    {
      cwd: fileURLToPath(new URL(`../../${folder}/`, import.meta.url)),
      env: { ...process.env, ...env },
      windowsHide: true,
      stdio: [attach ? "pipe" : "ignore", "pipe", "inherit"],
    },
  );
  const stop = () => child.kill();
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
  const ready = new Promise((resolve) =>
    lines.on("line", (line) => {
      const match = /Now listening on: (http:\/\/127\.0\.0\.1:\d+)\s*$/.exec(
        line,
      );
      if (match) resolve(match[1]);
    }),
  );
  const address = Promise.race([
    ready,
    exited.then((code) => {
      throw new Error(
        `${folder} exited before listening (exit ${code}). Build Board.slnx first.`,
      );
    }),
  ]);
  return { address, exited, monitor: attach?.(child, lines) };
}

function dotnetHost(folder, assembly, port, env, signal, { configuration, probe }) {
  return launch(folder, "dotnet",
    [`bin/${configuration}/net10.0/${assembly}.dll`, "--urls", `http://127.0.0.1:${port}`],
    { ...env, ...probe?.env }, signal, probe?.attach);
}

export async function startBoard({
  port = 5180,
  database,
  shutdown = new AbortController(),
  configuration = "Debug",
  probe,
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
    const board = dotnetHost(
      "Board/Presentation/WorkflowBoard.WebApi",
      "WorkflowBoard.WebApi",
      0,
      database ? { ...env, Board__Database: database } : env,
      shutdown.signal,
      host,
    );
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
