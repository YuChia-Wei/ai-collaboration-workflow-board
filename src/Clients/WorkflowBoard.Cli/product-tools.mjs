import {Client,StreamableHTTPClientTransport} from "@modelcontextprotocol/client";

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
    if (request) return await client.callTool(request);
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
