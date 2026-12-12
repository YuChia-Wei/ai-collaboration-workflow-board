import React, { useEffect, useState } from 'react';
import {sendCollaborationQuery, sha256Utf8} from './api.js';

const names = {
  'plan.revise':'修訂計畫與任務', 'document.append':'追加文件版本', 'workflow.start':'開始工作',
  'workflow.pause':'暫停', 'workflow.resume':'恢復', 'workflow.cancel':'取消工作', 'workflow.complete':'結束工作',
  'task.claim':'認領任務', 'task.progress':'回報進度', 'task.release':'交接並釋出任務',
  'task.block':'記錄阻礙並交接', 'task.unblock':'解除阻礙', 'task.complete':'提交任務成果',
  'task.cancel':'取消任務', 'decision.open':'提出決策', 'decision.resolve':'記錄決策',
  'handoff.record':'記錄交接', 'checkpoint.append':'新增檢查點'
};

export function WorkflowCommandForm({snapshot, locked, run}) {
  const [command,setCommand] = useState('plan.revise');
  const [fault,setFault] = useState('');
  const [advanced,setAdvanced] = useState(false);
  const [raw,setRaw] = useState('');
  const [taskId,setTaskId] = useState(snapshot.tasks[0]?.id || '');
  const [decisionId,setDecisionId] = useState(snapshot.decisions[0]?.id || '');
  const [planContent,setPlanContent] = useState('');
  const [loadingPlan,setLoadingPlan] = useState(false);
  const task = snapshot.tasks.find(t => t.id === taskId);
  const decision = snapshot.decisions.find(d => d.id === decisionId);
  const {workflow,workflow_ref} = snapshot;
  const priorPlan = workflow.plan;
  useEffect(() => {
    const controller = new AbortController();
    setPlanContent('');
    setLoadingPlan(command === 'plan.revise' && Boolean(priorPlan));
    if (command === 'plan.revise' && priorPlan)
      sendCollaborationQuery({workflowRef:workflow_ref,query:'document.read',payload:{document_ref:priorPlan},signal:controller.signal})
        .then(data => { if (!controller.signal.aborted) {setPlanContent(data.content);setLoadingPlan(false);} })
        .catch(e => {if (!controller.signal.aborted) setFault(e.message);});
    return () => controller.abort();
  },[command,priorPlan,workflow_ref]);
  const field = (name,label,options={}) => <label>{label}<input name={name} required {...options}/></label>;
  const longField = (name,label,required=true) => <label>{label}<textarea name={name} required={required}/></label>;
  const taskCommand = command.startsWith('task.');
  const needsHandoff = ['handoff.record','task.release','task.block'].includes(command) || command === 'task.cancel' && task?.assignment;

  async function payload(form) {
    const text = key => String(form.get(key) || '').trim();
    const lines = key => text(key).split('\n').map(s => s.trim()).filter(Boolean);
    const assignment = task?.assignment?.ref || null;
    const handoff = () => ({completed:text('completed'),remaining:text('remaining'),next_step:text('nextStep'),
      blockers:lines('blockers'),limitations:lines('limitations'),artifact_refs:[],next_actor_hint:null});
    const docs = priorPlan ? [priorPlan] : [];
    switch (command) {
      case 'workflow.start': case 'workflow.resume': return {};
      case 'workflow.pause': return {reason:text('reason')};
      case 'workflow.cancel': return {reason:text('reason'),remaining:text('remaining')};
      case 'workflow.complete': return {summary:text('summary'),document_refs:docs};
      case 'plan.revise': {
        const content = String(form.get('content'));
        const ref = {document_id:priorPlan?.document_id || 'plan', revision:(priorPlan?.revision || 0)+1, content_hash:await sha256Utf8(content)};
        const id = text('id');
        const definition = {id,title:text('title'),description:text('description'),scope:workflow.scope,
          completion_criteria:lines('criteria'),dependencies:form.getAll('dependency'),plan_basis:ref,inputs:[],expected_artifacts:[],decision_ids:[],workstream:null};
        return {plan:{document_id:ref.document_id,expected_document_revision:ref.revision-1,content},execution_impact:id?'declared':'none',
          task_changes:id?[{kind:'add',definition}]:[],unaffected_task_ids:snapshot.tasks.filter(t=>!['completed','cancelled'].includes(t.status)).map(t=>t.id),
          decision_dispositions:[],completion_requirements:[...workflow.completion_requirements,...(id && form.has('required') ? [{id:'req-'+id,description:definition.title,task_ids:[id],document_refs:[]}]:[])],
          requirement_dispositions:workflow.requirement_dispositions};
      }
      case 'document.append': return {document:{document_id:text('id'),expected_document_revision:Number(form.get('revision')),content:String(form.get('content'))},purpose:text('purpose')};
      case 'task.claim': return {task_id:task.id,expected_definition_revision:task.definition_revision,session:null};
      case 'task.progress': return {task_id:task.id,assignment,summary:text('summary'),evidence:[]};
      case 'task.release': return {task_id:task.id,assignment,handoff:handoff()};
      case 'task.block': return {task_id:task.id,assignment,handoff:handoff(),reason:text('reason')};
      case 'task.unblock': return {task_id:task.id,resolution:text('reason')};
      case 'task.cancel': return {task_id:task.id,assignment,handoff:assignment ? handoff() : null,reason:text('reason')};
      case 'task.complete': {
        const detail = await sendCollaborationQuery({workflowRef:workflow_ref,query:'task.read',payload:{
          task_id:task.id,definition_revision:task.definition_revision,at_revision:snapshot.revision}});
        const explanations = lines('criteria');
        if (explanations.length !== detail.definition.completion_criteria.length) throw new Error('請按工作定義逐項填寫每個完成條件的成果。');
        return {task_id:task.id,assignment,result:{summary:text('summary'),criterion_results:explanations.map((explanation,criterion_index)=>({
          criterion_index,explanation,outcome:'satisfied',evidence_ids:[]})),artifacts:[],evidence:[],limitations:lines('limitations')}};
      }
      case 'handoff.record': return {task_id:form.get('associated') || null,handoff:handoff()};
      case 'checkpoint.append': return {observation:text('observation'),next_step:text('nextStep'),document_refs:docs};
      case 'decision.open': return {decision_id:text('id'),question:text('question'),options:lines('options'),
        required_decider:form.get('decider')==='human'?{kind:'human'}:{kind:'subject',subject_id:text('subject')},
        blocks:{task_ids:form.getAll('blocked'),workflow_closure:form.has('closure')},basis:docs};
      case 'decision.resolve': return {decision_id:decision.id,expected_decision_revision:decision.revision,basis:decision.basis,
        outcome:text('outcome'),value:text('outcome')==='waived'?null:text('value'),reason:text('reason')};
      default: throw new Error('未知操作');
    }
  }

  async function submit(e) {
    e.preventDefault(); setFault('');
    try {
      const form = new FormData(e.currentTarget);
      const data = advanced ? JSON.parse(raw) : await payload(form);
      if (e.nativeEvent.submitter?.value === 'preview') {setRaw(JSON.stringify(data,null,2));setAdvanced(true);return;}
      await run(command,data);
    } catch (error) {setFault(error.message);}
  }
  return <section><h3>協作操作</h3><label>選擇操作<select value={command} onChange={e=>{
    setCommand(e.target.value);setFault('');setAdvanced(false);setRaw('');
  }}>{Object.entries(names).map(([id,title])=><option key={id} value={id}>{title}</option>)}</select></label>
  <form key={command} onSubmit={submit}><fieldset disabled={locked}>
    {advanced ? <label>命令內容 JSON<textarea rows={12} value={raw} onChange={e=>setRaw(e.target.value)} required/></label> : <>
    {taskCommand && <label>任務<select value={taskId} onChange={e=>setTaskId(e.target.value)} required>
      <option value="">選取任務</option>{snapshot.tasks.map(t=><option key={t.id} value={t.id}>{t.title}</option>)}</select></label>}
    {command==='plan.revise' && <>
      <label>計畫原文<textarea name="content" required rows={4} value={planContent} onChange={e=>setPlanContent(e.target.value)}/></label>
      {field('id','新增任務 ID（可留空）',{required:false})}{field('title','任務名稱',{required:false})}
      {longField('description','任務說明',false)}{longField('criteria','完成條件（每行一項）',false)}
      {snapshot.tasks.map(t=><label key={t.id}><input type="checkbox" name="dependency" value={t.id}/>前置任務 · {t.title}</label>)}
      <label><input type="checkbox" name="required" defaultChecked/>將新任務列為必要交付</label></>}
    {command==='document.append' && <>{field('id','文件 ID')}{field('revision','目前文件版次',{type:'number',min:0,defaultValue:0})}
      <label>用途<select name="purpose"><option value="supporting">參考資料</option><option value="result">成果</option></select></label>{longField('content','文件原文')}</>}
    {['task.progress','task.complete','workflow.complete'].includes(command) && longField('summary','成果或進度摘要')}
    {command==='task.complete' && <>{longField('criteria','依工作定義順序，每行說明一項完成條件的成果')}{longField('limitations','已知限制（每行一項）',false)}</>}
    {['workflow.pause','workflow.cancel','task.block','task.cancel','task.unblock','decision.resolve'].includes(command) && field('reason','原因或處置')}
    {command==='workflow.cancel' && longField('remaining','尚未完成的工作')}
    {command==='handoff.record' && <label>關聯任務<select name="associated"><option value="">整份工作</option>{snapshot.tasks.map(t=><option value={t.id} key={t.id}>{t.title}</option>)}</select></label>}
    {needsHandoff && <>{longField('completed','已完成')}{longField('remaining','待完成')}{field('nextStep','下一步')}{longField('blockers','阻礙（每行一項）',false)}{longField('limitations','限制（每行一項）',false)}</>}
    {command==='checkpoint.append' && <>{longField('observation','觀察結果')}{field('nextStep','下一步')}</>}
    {command==='decision.open' && <>{field('id','決策 ID')}{field('question','待決問題')}{longField('options','選項（每行一個）')}
      <label>決定者<select name="decider"><option value="subject">指定協作者</option><option value="human">可信人員</option></select></label>
      {field('subject','協作者 ID',{defaultValue:'local-owner',required:false})}
      {snapshot.tasks.map(t=><label key={t.id}><input type="checkbox" name="blocked" value={t.id}/>阻擋 · {t.title}</label>)}
      <label><input type="checkbox" name="closure"/>阻擋結案</label></>}
    {command==='decision.resolve' && <><label>決策<select value={decisionId} onChange={e=>setDecisionId(e.target.value)} required>
      <option value="">選取決策</option>{snapshot.decisions.map(d=><option key={d.id} value={d.id}>{d.question}</option>)}</select></label>
      <label>處置<select name="outcome"><option value="decided">決定</option><option value="waived">豁免</option></select></label>{field('value','決定內容',{required:false})}</>}
    </>}
    <button type="submit" disabled={loadingPlan}>{names[command]}</button>
    {advanced ? <button type="button" onClick={()=>setAdvanced(false)}>返回表單</button> :
      <button type="submit" value="preview" formNoValidate disabled={loadingPlan}>編輯完整命令內容</button>}
  </fieldset></form>{fault && <p role="alert">{fault}</p>}</section>;
}
