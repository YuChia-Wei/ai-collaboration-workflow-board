import {Client,StreamableHTTPClientTransport} from "@modelcontextprotocol/client";

// Backlog and delivery use GUIDs. Collaboration operation and workflow IDs are opaque.
function verifyReceipt(args,result){
  const data=result.structuredContent;
  if (!args.operation_id || result.isError && data?.accepted===undefined) return;
  const project=args.project_id.toLowerCase();
  const ref=data?.workflow_ref;
  const matches=args.workflow_id!==undefined
    ? ref?.project_id===project && ref.store_id==="local" && ref.namespace==="personal" &&
      ref.record_kind==="collaboration" && ref.workflow_id===args.workflow_id && data.operation_id===args.operation_id
    : (data?.productId??data?.product_id)===project &&
      (data.operationId??data.operation_id)===args.operation_id.toLowerCase();
  if (!matches || data.accepted!==!result.isError) throw new Error("invalid_receipt");
}

// Use Board's own typed inputs, grants and receipts on all three client paths.
// Open one stateless connection per operation so a restarted Board can change grants.
export async function productTools({endpoint,token,project,timeoutMs=15000},request,fetcher=fetch) {
  if (!project || request && request.arguments?.project_id!==project)
    throw new Error("Target outside selected project");
  const url=new URL("/mcp?group=product",endpoint);
  const client=new Client({name:"workflow-board-local",version:"1.0.0"});
  const deadline=AbortSignal.timeout(timeoutMs);
  const transport=new StreamableHTTPClientTransport(url,{
    fetch: (input,init={})=>{
      if (new URL(input.url??input,url).href!==url.href) throw new Error("Unexpected MCP endpoint");
      return fetcher(input,{...init,redirect:"error",signal:init.signal?AbortSignal.any([deadline,init.signal]):deadline});
    },
    requestInit:{headers:token?{Authorization:"Bearer "+token}:{}}
  });
  try {
    await client.connect(transport);
    if (request) {
      const result=await client.callTool(request);
      verifyReceipt(request.arguments,result);
      return result;
    }
    const {tools}=await client.listTools();
    return tools.map(tool=>{
      const input=tool.inputSchema.properties.project_id;
      return {...tool,inputSchema:{...tool.inputSchema,properties:{...tool.inputSchema.properties,
        project_id:{...input,const:project}}}};
    });
  } finally {
    await client.close();
  }
}
