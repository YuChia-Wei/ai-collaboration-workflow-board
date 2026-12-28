import {execFileSync} from "node:child_process";
import {readFileSync} from "node:fs";
import {pathToFileURL} from "node:url";

const subject = /^(docs|workflow|feat|fix|refactor|test|chore|merge)\((?:#\d+(?:,#\d+)*|[a-z0-9][a-z0-9-]*)\): \S.*$/;
const attribution = /^Co-Authored-By: .+ \([^,()\n]+, [^,()\n]+\) <noreply@[^ >]+>$/;
const sections = ["Why", "What", "Validation", "Workflow"];

export function check(message, workflow, agent = false) {
  const lines = message.trimEnd().split(/\r?\n/);
  if (!subject.test(lines[0])) throw Error("Expected type(scope) or type(#issue) and a summary");
  const labels = sections.map(s => lines.indexOf(s + ":"));
  if (workflow || lines[0].startsWith("workflow(") || labels[3] !== -1) {
    for (const [i,start] of labels.entries()) {
      const end = labels[i+1] ?? lines.length;
      const body = lines.slice(start+1,end).filter(l => !/^(Co-Authored-By|Assessment-Id):/.test(l)).join("\n").trim();
      if (start < 2 || start >= end || !body) throw Error("Missing or unordered " + sections[i]);
      if (i === 3 && workflow && body !== workflow) throw Error("Wrong workflow identity");
    }
  }
  const ids = lines[0].match(/\bASM-\d{8}-(?:\d{2}-[a-z0-9]{3}|\d{3})\b/g) ?? [];
  for (const id of ids) if (!lines.includes("Assessment-Id: "+id)) throw Error("Missing Assessment-Id for "+id);
  const trailers = lines.filter(line=>/^co-authored-by:.*<noreply@/i.test(line));
  if (trailers.slice(1).some(t=>!t.includes(" Sub-Agent ("))) throw Error("Identify additional AI contributors as Sub-Agent");
  if (agent && !trailers.length) throw Error("Missing actual AI attribution");
  if (trailers.length && (trailers.some(t=>!attribution.test(t)) || trailers.at(-1)!==lines.at(-1)))
    throw Error("AI attribution must include runtime, model and effort and end the message");
}

function main(args) {
  const option = flag => args.includes(flag) ? args[args.indexOf(flag)+1] : undefined;
  const validate = text => check(text, option("--workflow"), args.includes("--agent"));
  if (option("--file")) return validate(readFileSync(option("--file"), "utf8"));
  const git = (...argv) => execFileSync("git",argv,{encoding:"utf8"}).trimEnd();
  const range = option("--range");
  if (!range || range.startsWith("-")) throw Error("Supply --file PATH or --range BASE..TIP");
  const commits = git("rev-list","--no-merges",range,"--").split("\n").filter(Boolean);
  for (const hash of commits) {
    try { validate(git("show","-s","--format=%B",hash)); }
    catch (error) { throw Error(hash+" "+error.message); }
  }
  console.log("Validated "+commits.length+" non-merge commit messages");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main(process.argv.slice(2));
