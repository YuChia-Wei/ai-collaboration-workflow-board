import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";
import collaboration from "../../BC-Contracts/Collaboration/schema.json" with { type: "json" };
import replica from "../../BC-Contracts/SourceReplica/schema.json" with { type: "json" };
import {createRemoteCollaborationClient} from "../WorkflowBoard.Cli/client.mjs";
import {parseContractJson} from "../WorkflowBoard.Cli/strict-json.mjs";
import {productTools} from "../WorkflowBoard.Cli/product-tools.mjs";

const serverInfo = { name: "workflow-board", version: "1.0.0" };
const protocols = ["2025-11-25", "2025-06-18"];
const schemas = [
  {path:"collaboration", prefix:"board", schema:collaboration},
  {path:"source-replica", prefix:"source", schema:replica}
];
const isObject = value => value !== null && typeof value === "object" && !Array.isArray(value);

function toolsFor(schema, kind) {
  return schema.$defs[kind].oneOf.map(variant => {
    const operation = variant.properties[kind].const;
    const definitions = {};
    function collect(value) {
      if (!isObject(value) && !Array.isArray(value)) return;
      if (value.$ref?.startsWith("#/$defs/")) {
        const key = value.$ref.slice(8);
        if (!Object.hasOwn(definitions, key)) {
          definitions[key] = schema.$defs[key];
          collect(definitions[key]);
        }
      }
      Object.values(value).forEach(collect);
    }
    collect(variant);
    return {operation, inputSchema:{...variant, $defs:definitions}};
  });
}

export function createMcpServer({endpoint, project, token, fetcher = fetch}) {
  const origin = new URL(endpoint);
  if (!["127.0.0.1","localhost","[::1]"].includes(origin.hostname) || origin.protocol !== "http:" ||
      origin.username || origin.password || origin.pathname !== "/" || origin.search || origin.hash)
    throw new Error("請提供本機 Board gateway 網址。");
  let initialized = false;
  const config = {
    endpoint:origin.origin, store:"local", namespace:"personal", project:project || null, token, timeoutMs:15000
  };
  const client = createRemoteCollaborationClient(config,fetcher);
  const tools = schemas.flatMap(({path,prefix,schema}) => ["query","command"].flatMap(kind =>
    toolsFor(schema,kind).map(({operation,inputSchema}) => ({
      name:prefix+"_"+operation.replaceAll(".","_"),inputSchema,description:operation,
      annotations:{readOnlyHint:kind==="query",idempotentHint:true,openWorldHint:false},path,kind,operation
    }))));
  const problem = (outcome) => outcome.data?.category ? outcome.data :
    {error:outcome.error?.code || "board_unavailable",category:"unavailable",details:{}};
  async function available() {
    const identity = await client.access();
    if(identity.status !== "ok") throw problem(identity);
    const catalog = tools.filter(t => t.path === "collaboration" && t.operation.startsWith("project.") &&
      (project || t.operation === "project.list") && (t.kind === "query" || identity.data.canPlan));
    if(!project)return catalog;
    const ref={store_id:"local",namespace:"personal",project_id:project};
    const [collaborationCapabilities, sourceCapabilities] = await Promise.all([
      client.query({service_contract_version:"workflow-board/collaboration/2",schema_version:"2.0",query:"capabilities",payload:ref}),
      client.query({service_contract_version:"workflow-board/source-replica/1",schema_version:"1.0",project_ref:ref,query:"replica.capabilities",payload:{}})
    ]);
    for(const [path,capabilities] of [["collaboration",collaborationCapabilities],["source-replica",sourceCapabilities]]){
      if(capabilities.status !== "ok"){
        // A new product can still be registered before either product-scoped store exists.
        if(["unsupported","not_found"].includes(capabilities.data?.category))continue;
        throw problem(capabilities);
      }
      catalog.push(...tools.filter(t => t.path===path && !t.operation.startsWith("project.") &&
        capabilities.data[t.kind === "query" ? "queries" : "commands"].includes(t.operation)));
    }
    return catalog;
  }
  return async function handle(request) {
    const id = request?.id ?? null;
    const bad = (code,message,data) => ({jsonrpc:"2.0",id,error:{code,message,...(data && {data})}});
    const reply = result => ({jsonrpc:"2.0",id,result});
    if (!isObject(request) || request.jsonrpc !== "2.0" || typeof request.method !== "string")
      return bad(-32600,"Invalid Request");
    if (id === null) return undefined;
    const toolResult = (payload,isError) => reply({isError,structuredContent:payload,content:[{type:"text",text:JSON.stringify(payload)}]});
    const p = request.params ?? {};
    if (!isObject(p)) return bad(-32602,"Invalid params");
    if (request.method === "initialize") {
      if (typeof p.protocolVersion !== "string" || !isObject(p.capabilities) || !isObject(p.clientInfo))
        return bad(-32602,"Invalid initialization parameters");
      initialized = true;
      return reply({protocolVersion:protocols.includes(p.protocolVersion) ? p.protocolVersion : protocols[0],
        capabilities:{tools:{}},serverInfo});
    }
    if (request.method === "ping") return reply({});
    if (!initialized) return bad(-32002,"Server not initialized");
    if (!["tools/list","tools/call"].includes(request.method)) return bad(-32601,"Method not found");
    try {
      if(request.method === "tools/list"){
        const offered=await available();
        const descriptors=offered.map(({path,kind,operation,...descriptor})=>descriptor);
        if(project) descriptors.push(...await productTools(config,null,fetcher));
        return reply({tools:descriptors});
      }
      const entry = tools.find(t=>t.name===p.name);
      const envelope = p.arguments;
      if(!entry && project && typeof p.name==="string" && p.name.startsWith("board_")){
        if(!isObject(envelope) || envelope.project_id!==project)
          return bad(-32602,"Target outside selected project");
        return reply(await productTools(config,{name:p.name,arguments:envelope},fetcher));
      }
      if (!entry || !isObject(envelope) || envelope[entry.kind] !== entry.operation)
        return bad(-32602,"Tool name or arguments invalid");
      const target = envelope.workflow_ref ?? envelope.project_ref ?? envelope.payload?.workflow_ref ??
        envelope.payload?.project_ref ?? envelope.payload;
      if ((target?.project_id && project && target.project_id !== project) ||
          target?.store_id && target.store_id !== "local" || target?.namespace && target.namespace !== "personal")
        return bad(-32602,"Target outside selected project");
      if(!(await available()).includes(entry))
        return toolResult({error:"forbidden",category:"forbidden",details:{}},true);
      const outcome = entry.kind === "command" ? await client.submit(envelope) : await client.query(envelope);
      if(!outcome.command_sent && outcome.error?.code?.endsWith("_or_scope"))
        return bad(-32602,"Tool arguments do not match the selected contract");
      return toolResult(outcome.data ?? outcome,!["ok","accepted"].includes(outcome.status));
    } catch(error) {
      const detail=error?.category ? error : {error:"board_unavailable",category:"unavailable",details:{}};
      return request.method==="tools/list" ? bad(-32001,detail.error,detail) : toolResult(detail,true);
    }
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const handle = createMcpServer({endpoint:process.env.BOARD_ENDPOINT || "http://127.0.0.1:5180",
    project:process.env.BOARD_PROJECT_ID, token:process.env.WORKFLOW_BOARD_TOKEN});
  for await (const line of createInterface({input:process.stdin,crlfDelay:Infinity})) {
    let response;
    try { response = await handle(parseContractJson(line, 1_048_576)); }
    catch { response = {jsonrpc:"2.0",id:null,error:{code:-32700,message:"Parse error"}}; }
    if (response) process.stdout.write(JSON.stringify(response)+"\n");
  }
}
