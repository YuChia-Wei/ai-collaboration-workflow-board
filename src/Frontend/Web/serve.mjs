import { createServer } from "node:http";
import { readFile } from "node:fs/promises";

// Local launcher for the same static build that Nginx serves in Compose.
const assets = new Map();
for (const [file, type] of [
  ["index.html", "text/html; charset=utf-8"],
  ["app.js", "text/javascript; charset=utf-8"],
  ["app.css", "text/css; charset=utf-8"],
]) {
  const body = await readFile(new URL("./dist/" + file, import.meta.url));
  assets.set("/" + file, { type, body });
}
assets.set("/", assets.get("/index.html"));
const server = createServer((req, res) => {
  const asset = assets.get(req.url.split("?", 1)[0]);
  if (!asset || (req.method !== "GET" && req.method !== "HEAD")) {
    res.writeHead(404).end();
    return;
  }
  res.writeHead(200, { "Content-Type": asset.type, "Content-Length": asset.body.length });
  res.end(req.method === "HEAD" ? undefined : asset.body);
});
server.listen(Number(process.env.PORT ?? 5173), "127.0.0.1", () => {
  console.log(`Now listening on: http://127.0.0.1:${server.address().port}`);
});
