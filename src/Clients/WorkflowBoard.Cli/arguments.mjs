export const CLI_VERSION='0.1.0';
export const ENVELOPE=Object.freeze({service_contract_version:'workflow-board/collaboration/2',schema_version:'2.0'});
export class CliError extends Error{
 constructor(code,exitCode=2){super(code);this.code=code;this.exitCode=exitCode;}
}
const fail=code=>{throw new CliError(code);};
const general=['endpoint','store','namespace','project','timeout-ms','json'];
const optionsByCommand={
 tools:[],tool:['name','file'],
 projects:['limit','cursor'],capabilities:[],find:['query','limit','cursor'],context:['workflow','limit','all'],
 page:['workflow','section','cursor','at-revision'],
 task:['workflow','task','at-revision','definition-revision'],
 decision:['workflow','decision','at-revision','decision-revision'],
 document:['workflow','document','document-revision','hash'],
 operation:['workflow','operation'],query:['file'],submit:['file'],
};
const flags=new Set(['json','all']);
const validId=value=>typeof value==='string'&&/^[A-Za-z0-9][A-Za-z0-9._-]{0,159}$/.test(value)&&!['constructor','prototype','__proto__'].includes(value);
const integer=(value,min,max)=>{
 if(!/^(0|[1-9][0-9]*)$/.test(value??''))fail('invalid_integer');
 const number=Number(value);
 if(!Number.isSafeInteger(number)||number<min||number>max)fail('invalid_integer');
 return number;
};

export function parseArguments(argv,env){
 if(!argv.length||argv[0]==='help'||argv[0]==='--help')return {command:'help',json:argv.includes('--json')};
 if(argv[0]==='version'||argv[0]==='--version')return {command:'version',json:argv.includes('--json')};
 const [command,...args]=argv;
 if(!Object.hasOwn(optionsByCommand,command))fail('unknown_command');
 const allowed=new Set([...general,...optionsByCommand[command]]);
 const options=Object.create(null);
 for(let i=0;i<args.length;i++){
  if(!args[i].startsWith('--'))fail('unexpected_argument');
  const name=args[i].slice(2);
  if(!allowed.has(name)||Object.hasOwn(options,name))fail('unknown_or_duplicate_option');
  if(flags.has(name)){options[name]=true;continue;}
  if(args[i+1]===undefined||args[i+1].startsWith('--'))fail('missing_option_value');
  options[name]=args[++i];
 }
 const endpoint=options.endpoint??env.WORKFLOW_BOARD_ENDPOINT??'http://127.0.0.1:5180';
 const store=options.store??env.WORKFLOW_BOARD_STORE??'local';
 const namespace=options.namespace??env.WORKFLOW_BOARD_NAMESPACE??'personal';
 if(!endpoint||!validId(store)||namespace!=='personal')fail('endpoint_store_namespace_required');
 let url;try{url=new URL(endpoint);}catch{fail('invalid_endpoint');}
 if(url.username||url.password||url.search||url.hash||url.pathname!=='/')fail('endpoint_must_be_origin');
 if(url.protocol!=='http:'||!['127.0.0.1','localhost','[::1]'].includes(url.hostname))fail('local_gateway_required');
 const token=env.WORKFLOW_BOARD_TOKEN;
 const project=options.project??env.WORKFLOW_BOARD_PROJECT_ID;
 if(project!==undefined&&!validId(project))fail('invalid_project');
 if(!project&&!['projects','query','submit'].includes(command))fail('project_required');
 const envelope=ENVELOPE;
 const projectScope=project?{project_id:project}:{};
 const timeoutMs=integer(options['timeout-ms']??'15000',100,120000);
 const required=name=>options[name]??fail('missing_'+name.replaceAll('-','_'));
 const positive=name=>integer(required(name),1,Number.MAX_SAFE_INTEGER);
 const ref=()=>({store_id:store,namespace,record_kind:'collaboration',...projectScope,workflow_id:required('workflow')});
 let query,payload;
 switch(command){
  case 'tools':case 'tool':
   if(store!=='local')fail('local_store_required');
   return {command,endpoint:url.origin,project,timeoutMs,token,
    ...(command==='tool'?{name:required('name'),file:required('file')}:{})};
  case 'projects':query='project.list';payload={store_id:store,namespace,limit:integer(options.limit??'100',1,100),cursor:options.cursor??null};break;
  case 'capabilities':query='capabilities';payload={store_id:store,namespace,...projectScope};break;
  case 'find':query='workflow.find';payload={store_id:store,namespace,...projectScope,q:options.query??'',limit:integer(options.limit??'20',1,50),cursor:options.cursor??null};break;
  case 'context':query='workflow.context';payload={workflow_ref:ref(),limit:integer(options.limit??'20',1,20)};break;
  case 'page':query='context.page';payload={workflow_ref:ref(),section:required('section'),cursor:required('cursor')};positive('at-revision');break;
  case 'task':query='task.read';payload={workflow_ref:ref(),task_id:required('task'),at_revision:positive('at-revision'),definition_revision:positive('definition-revision')};break;
  case 'decision':query='decision.read';payload={workflow_ref:ref(),decision_id:required('decision'),at_revision:positive('at-revision'),decision_revision:positive('decision-revision')};break;
  case 'document':query='document.read';payload={workflow_ref:ref(),document_ref:{document_id:required('document'),revision:positive('document-revision'),content_hash:required('hash')}};break;
  case 'operation':query='operation.get';payload={workflow_ref:ref(),operation_id:required('operation')};break;
  default:required('file');
 }
 return {command,json:!!options.json,all:!!options.all,endpoint:url.origin,store,namespace,project:project??null,version:envelope.schema_version,timeoutMs,token,
  file:options.file,atRevision:options['at-revision']===undefined?undefined:positive('at-revision'),
  input:query?{...envelope,query,payload}:null};
}

export const HELP=`Workflow Board CLI ${CLI_VERSION}
Usage: workflow-board <command> [options]

  projects   [--limit 1..100] [--cursor CURSOR]
  capabilities
  find       [--query TEXT] [--limit 1..50] [--cursor CURSOR]
  context    --workflow ID [--limit 1..20] [--all]
  page       --workflow ID --section tasks|decisions|handoffs --cursor CURSOR --at-revision N
  task       --workflow ID --task ID --at-revision N --definition-revision N
  decision   --workflow ID --decision ID --at-revision N --decision-revision N
  document   --workflow ID --document ID --document-revision N --hash sha256:...
  operation  --workflow ID --operation ID
  query      --file query.json
  submit     --file command.json
  tools      List native backlog, Sprint, PBI and delivery tools for the selected project
  tool       --name TOOL --file arguments.json (project_id must match --project)
  help | version

Local gateway: http://127.0.0.1:5180; store local, namespace personal. Select with --project ID or WORKFLOW_BOARD_PROJECT_ID.\n`;
