import React, {useEffect, useMemo, useRef, useState} from 'react';
import {buildWorkflowRef,createCollaborationCommandRequest,createPlanningOperationRequest,formatSavedPbiLabel,
  generateOperationId,isExternalPbi,loadWorkflowContext,pbiSelectionKey,sendCollaborationQuery,statusLabel,toPbiSelectionPayload} from './api.js';
import {ReviewDraftPanel, downloadFile} from './ReviewDraftPanel.jsx';
import {WorkflowCommandForm} from './WorkflowCommandForm.jsx';

function documents(value, found=new Map()) {
  if (!value || typeof value!=='object') return [...found.values()];
  if (value.document_id && Number.isInteger(value.revision) && value.content_hash) {
    found.set(JSON.stringify([value.document_id,value.revision,value.content_hash]),value);
  } else for (const child of Object.values(value)) documents(child,found);
  return [...found.values()];
}

function DocumentReader({workflowRef, documentRef}) {
  const [record,setRecord] = useState(null);
  const [error,setError] = useState('');
  async function open() {
    setError('');
    try {
      const value = await sendCollaborationQuery({workflowRef,query:'document.read',payload:{document_ref:documentRef}});
      setRecord(value);
    } catch(e) {setRecord(null);setError(e.message);}
  }
  return <div><button onClick={open}>{documentRef.document_id} · r{documentRef.revision}</button>
    {error && <p role="alert">{error}</p>}
    {record && <div><pre>{record.content}</pre><button onClick={()=>downloadFile(record.content,record.ref.document_id+'.txt','text/plain;charset=utf-8')}>下載原文</button>
      <button onClick={()=>setRecord(null)}>收合原文</button></div>}</div>;
}

function Artifacts({items,workflowRef}) {
  return items.map(({kind,ref},index)=>kind==='document'
    ? <DocumentReader key={index} workflowRef={workflowRef} documentRef={ref}/>
    : <p key={index}>{ref.original} · {ref.provider || '來源未知'} · {ref.source_version || '版次未知'} · {ref.availability}</p>);
}

function Evidence({record,workflowRef}) {
  return <article><p>{record.id} · {record.summary} · {record.outcome}</p>
    {record.observed_at && <p>觀察時間 · {record.observed_at}</p>}
    {record.limitations.length>0 && <p>限制 · {record.limitations.join('、')}</p>}
    <Artifacts items={record.artifact_refs} workflowRef={workflowRef}/></article>;
}

function TaskCard({summary,snapshot}) {
  const [detail,setDetail] = useState(null);
  const [fault,setFault] = useState('');
  const button = useRef(null);
  async function read() {
    setFault('');
    try {
      setDetail(await sendCollaborationQuery({workflowRef:snapshot.workflow_ref,query:'task.read',payload:{
        task_id:summary.id,definition_revision:summary.definition_revision,at_revision:snapshot.revision}}));
    } catch(e) {setFault(e.message);}
  }
  const unmet = summary.dependencies.filter(id=>!snapshot.tasks.some(t=>t.id===id && t.status==='completed'));
  return <article><button ref={button} onClick={read} aria-expanded={Boolean(detail)}>{summary.title}</button>
    <p>{summary.assignment?.actor?.subject_id || '尚無承接者'}</p>
    {unmet.length>0 && <p>尚待前置任務 · {unmet.join('、')}</p>}
    {summary.blocking_decision_ids.length>0 && <p>等待決策 · {summary.blocking_decision_ids.join('、')}</p>}
    {(snapshot.handoffs.filter(h=>h.task_id===summary.id).at(-1)?.handoff.blockers || []).map(b=><p key={b}>{b}</p>)}
    {fault && <p role="alert">{fault}</p>}
    {detail && <section><p>{detail.definition.description}</p><ul>{detail.definition.completion_criteria.map((c,i)=><li key={i}>{c}</li>)}</ul>
      <p>工作定義版次 {summary.definition_revision}</p>
      <p>任務範圍 · {detail.definition.scope.included}　排除 · {detail.definition.scope.excluded || '未列出'}</p>
      <Artifacts items={detail.definition.inputs} workflowRef={snapshot.workflow_ref}/>
      {detail.result && <><h5>成果</h5><p>{detail.result.summary}</p>{detail.result.criterion_results.map(c=><p key={c.criterion_index}>{c.explanation}</p>)}
        <Artifacts items={detail.result.artifacts} workflowRef={snapshot.workflow_ref}/>
        {detail.result.evidence.map(e=><Evidence key={e.id} record={e} workflowRef={snapshot.workflow_ref}/>)}
        {detail.result.limitations.length>0 && <p>限制 · {detail.result.limitations.join('、')}</p>}</>}
      {!detail.result?.evidence?.length && <p>尚無任務成果證據。</p>}
      <DocumentReader workflowRef={snapshot.workflow_ref} documentRef={detail.definition.plan_basis}/>
      <button onClick={()=>{setDetail(null);button.current?.focus();}}>收合任務</button></section>}
  </article>;
}

function Decision({decision,snapshot}) {
  const [detail,setDetail] = useState(null);
  const [error,setError] = useState('');
  async function read() {
    try {setDetail(await sendCollaborationQuery({workflowRef:snapshot.workflow_ref,query:'decision.read',payload:{
      decision_id:decision.id,decision_revision:decision.revision,at_revision:snapshot.revision}}));}
    catch(e){setError(e.message);}
  }
  return <div><button onClick={read}>{decision.question} · {decision.status}</button>
    {error && <p role="alert">{error}</p>}
    {detail && <div><p>選項 · {detail.options.join('、')}</p><p>決定 · {detail.resolution?.value ?? '尚無決定'}</p>
      {detail.resolution && <p>處置 · {detail.resolution.outcome}　理由 · {detail.resolution.reason}　決定者 · {detail.resolution.actor.subject_id}</p>}
      {documents(detail).map(d=><DocumentReader key={d.content_hash+d.document_id+d.revision} workflowRef={snapshot.workflow_ref} documentRef={d}/>)}
      <button onClick={()=>setDetail(null)}>收合決策</button></div>}</div>;
}

function WorkLinks({workflow,productId,available,canPlan,locked,submit}) {
  const [selected,setSelected] = useState([]);
  const linked = new Set(workflow.pbis.map(pbiSelectionKey));
  const choices = available.filter(p=>!linked.has(pbiSelectionKey(p)));
  function url(p) {
    const url = new URL(location.href);
    url.search = '';
    url.searchParams.set('board',isExternalPbi(p)?'catalog':'scrum');
    if (isExternalPbi(p)) {url.searchParams.set('repo',p.repository_id);url.searchParams.set('issue',p.issue_id);}
    else url.searchParams.set('item',p.item_id);
    url.hash = productId;
    return url.href;
  }
  async function action(type,pbis) {
    const ok = await submit(createPlanningOperationRequest({productId,workflowId:workflow.workflow_id,operationId:generateOperationId(),
      body:{type,expectedRevision:workflow.revision,pbis:pbis.map(p=>toPbiSelectionPayload(p))}}));
    if(ok) setSelected([]);
  }
  return <section><h3>關聯工作項目</h3>
    {workflow.pbis.map(p=><p key={pbiSelectionKey(p)}><a href={url(p)}>{formatSavedPbiLabel(p)}</a>
      {canPlan && <button disabled={locked} onClick={()=>action('workflow.unlink',[p])}>解除關聯</button>}</p>)}
    {!workflow.pbis.length && <p>目前沒有關聯工作項目。</p>}
    {canPlan && choices.length>0 && <fieldset disabled={locked}><legend>補連工作項目</legend>
      {choices.map(p=>{const key=pbiSelectionKey(p);return <label key={key}><input type="checkbox" checked={selected.includes(key)}
        onChange={e=>setSelected(prior=>e.target.checked?[...prior,key]:prior.filter(k=>k!==key))}/>{p.title}</label>;})}
      <button disabled={!selected.length} onClick={()=>action('workflow.link',choices.filter(p=>selected.includes(pbiSelectionKey(p))))}>連結所選項目</button></fieldset>}
    <details><summary>建立與關聯歷史</summary>{workflow.history.map(e=><div key={e.revision}><p>r{e.revision} · {e.action} · {e.at}</p>
      {e.pbis.map(p=><p key={pbiSelectionKey(p)}><a href={url(p)}>{formatSavedPbiLabel(p)}</a> · {p.source_version}</p>)}</div>)}</details>
  </section>;
}

export function WorkflowDetail({productId,planningWorkflow,backlogItems=[],catalogItems=[],canPlan,pendingOp,onRunOperation,onBackToBoard,onRefreshPlanning}) {
  const workflowId = planningWorkflow.workflow_ref.workflow_id;
  const ref = useMemo(()=>buildWorkflowRef(workflowId,productId),[workflowId,productId]);
  const [context,setContext] = useState(null);
  const snapshot = context?.revision === planningWorkflow.revision ? context : null;
  const refreshing = useRef(false);
  const [fault,setFault] = useState('');
  const [attempt,setAttempt] = useState(0);
  const [tab,setTab] = useState('工作內容');
  const [dirty,setDirty] = useState(false);
  useEffect(()=>{
    const c = new AbortController();
    setFault('');setContext(null);
    loadWorkflowContext(ref,c.signal).then(value=>{
      if (c.signal.aborted) return;
      if (value.revision !== planningWorkflow.revision) {
        // Retry the pair once. A busy workflow must not cause an endless refresh loop.
        if (refreshing.current) {
          setFault('工作版本已變更，請重新讀取工作後再操作。');
          return;
        }
        refreshing.current = true;
        return onRefreshPlanning(c.signal).then(() => {
          if (!c.signal.aborted) setFault('工作版本已變更，請重新讀取工作後再操作。');
        });
      }
      refreshing.current = false;
      setContext(value);
    }).catch(e=>{if (!c.signal.aborted) setFault(e.message);});
    return ()=>c.abort();
  },[ref,planningWorkflow.revision,attempt,onRefreshPlanning]);
  function leave() {
    if (dirty && !window.confirm('捨棄未送出的審閱草稿？取消會保留草稿。')) return false;
    setDirty(false);return true;
  }
  const submit = op => onRunOperation(op,'已保存工作修訂。');
  const groups = ['pending','in_progress','blocked','completed',...new Set((snapshot?.tasks || []).map(t=>t.status).filter(s=>!['pending','in_progress','blocked','completed'].includes(s)))];
  return <section aria-label="工作詳情"><button disabled={Boolean(pendingOp)} onClick={onBackToBoard}>返回 Workflow Board</button>
    <h2>{planningWorkflow.title}</h2><p>{statusLabel(planningWorkflow.status)} · r{planningWorkflow.revision} · {workflowId}</p>
    <button onClick={async ()=>{if (leave()) {
      refreshing.current = false;
      setContext(null);
      await onRefreshPlanning();
      setAttempt(n=>n+1);
    }}} disabled={Boolean(pendingOp)}>重新讀取工作</button>
    {fault && <p role="alert">{fault}</p>}
    {snapshot && <div key={snapshot.revision}><nav className="tabs">{['工作內容','協作操作','審閱草稿'].filter(t=>canPlan||t!=='協作操作').map(t=>
      <button aria-pressed={tab===t} key={t} onClick={()=>{if (t!==tab && leave()) setTab(t);}}>{t}</button>)}</nav>
      {tab==='審閱草稿' ? <ReviewDraftPanel snapshot={snapshot} onDirtyChange={setDirty}/> :
       tab==='協作操作' && canPlan ? <WorkflowCommandForm snapshot={snapshot} locked={Boolean(pendingOp)}
          run={(command,payload)=>submit(createCollaborationCommandRequest({workflowRef:ref,operationId:generateOperationId(),
            expectedRevision:snapshot.revision,command,payload}))}/> :
       <><h3>目標與範圍</h3><p>{snapshot.workflow.goal}</p><p>包含 · {snapshot.workflow.scope.included}</p><p>排除 · {snapshot.workflow.scope.excluded || '未列出'}</p>
        {snapshot.workflow.external_work_refs.map((r,i)=><p key={i}>{r.original} · {r.availability} · {r.observed_at}</p>)}
        {snapshot.missing.map(m=><p key={m.kind+m.ref} role="status">{m.kind} · {m.ref} · {m.reason}</p>)}
        <WorkLinks workflow={planningWorkflow} productId={productId} available={[...backlogItems,...catalogItems]} canPlan={canPlan} locked={Boolean(pendingOp)} submit={submit}/>
        <h3>任務</h3><div className="stage-board">{groups.map(status=><section key={status}><h4>{statusLabel(status)}</h4>
          {snapshot.tasks.filter(t=>t.status===status).map(t=><TaskCard key={t.id} summary={t} snapshot={snapshot}/>)}</section>)}</div>
        <h3>決策</h3>{snapshot.decisions.length===0 ? <p>尚無決策。</p> : snapshot.decisions.map(d=><Decision key={d.id} decision={d} snapshot={snapshot}/>)}
        <h3>文件</h3>{documents([snapshot,planningWorkflow]).map(d=><DocumentReader key={d.content_hash+d.document_id+d.revision} workflowRef={ref} documentRef={d}/>)}
        <h3>交接與下一步</h3>{snapshot.handoffs.map(h=><article key={h.id}><p>{h.handoff.completed}</p><p>待完成 · {h.handoff.remaining}</p>
          <p>下一步 · {h.handoff.next_step}</p><p>阻礙 · {h.handoff.blockers.join('、') || '無'}</p><p>限制 · {h.handoff.limitations.join('、') || '無'}</p>
          <Artifacts items={h.handoff.artifact_refs} workflowRef={ref}/></article>)}
        <h3>檢查點與證據</h3>{(planningWorkflow.checkpoints||[]).map(c=><p key={c.id}>{c.observation} · {c.next_step}</p>)}
        {(planningWorkflow.evidence||[]).map(e=><Evidence key={e.id} record={e} workflowRef={ref}/>)}
        <p>工作階段終止 · 未知　人類接受成果 · 未知</p>
       </>}
    </div>}
  </section>;
}
