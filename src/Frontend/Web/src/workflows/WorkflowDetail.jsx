import React, {useEffect, useLayoutEffect, useMemo, useRef, useState} from 'react';
import {Dialog, FlightArt, Icon, useRecent} from '../ui.jsx';
import {TASK_BOARD_COLUMNS,assignedToBoard,claimPayload,readTask,formatDateTime,buildWorkflowRef,createCollaborationCommandRequest,createPlanningOperationRequest,formatSavedPbiLabel,
  generateOperationId,isExternalPbi,loadWorkflowContext,pbiSelectionKey,sendCollaborationQuery,statusLabel,toPbiSelectionPayload,writeUrlState} from './api.js';
import {ReviewDraftPanel, downloadFile} from './ReviewDraftPanel.jsx';
import {WorkflowCommandForm,actionLabel,savedAction} from './WorkflowCommandForm.jsx';

function documents(value, found=new Map()) {
  if (!value || typeof value!=='object') return [...found.values()];
  if (value.document_id && Number.isInteger(value.revision) && value.content_hash) {
    found.set(JSON.stringify([value.document_id,value.revision,value.content_hash]),value);
  } else for (const child of Object.values(value)) documents(child,found);
  return [...found.values()];
}

function DocumentReader({workflowRef, documentRef, label, caption}) {
  const [record,setRecord] = useState(null);
  const [error,setError] = useState('');
  async function open() {
    if (record) {setRecord(null);return;}
    setError('');
    try {
      const value = await sendCollaborationQuery({workflowRef,query:'document.read',payload:{document_ref:documentRef}});
      setRecord(value);
    } catch(e) {setRecord(null);setError(e.message);}
  }
  const content = record && <div className="wf-stack"><pre>{record.content}</pre>
    <div className="wf-row">
      <button onClick={()=>downloadFile(record.content,record.ref.document_id+'.txt','text/plain;charset=utf-8')}>下載原文</button>
    </div>
  </div>;
  return <div><button className={label?undefined:"wf-fold"} onClick={open} aria-haspopup={label?'dialog':undefined} aria-expanded={Boolean(record)}>
      <Icon name={label?'book':'right'} size={15}/>{label || caption || documentRef.document_id+' · r'+documentRef.revision}</button>
    {error && <p role="alert">{error}</p>}
    {record && label ? <Dialog title={label} onDismiss={()=>setRecord(null)}>{content}</Dialog> : content}</div>;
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

function finished(workflow) {
  return ['completed','cancelled'].includes(workflow.status);
}

function canStart({workflow,tasks}) {
  return workflow.status==='draft' && workflow.plan && tasks.some(t=>t.ready);
}

function WorkMenu({snapshot,edit}) {
  const menu = useRef(null);
  const status = snapshot.workflow.status;
  const actions = [
    canStart(snapshot) && 'workflow.start',
    status==='active' && 'workflow.pause',
    status==='paused' && 'workflow.resume',
    status!=='draft' && 'workflow.complete',
    'workflow.cancel'
  ].filter(Boolean);
  function close() {
    menu.current.open = false;
    menu.current.querySelector('summary').focus({preventScroll:true});
  }
  return <details className="wf-work-menu" ref={menu}
    onBlur={e=>{if (!e.currentTarget.contains(e.relatedTarget)) e.currentTarget.open=false;}}
    onKeyDown={e=>{if (e.key==='Escape') close();}}>
    <summary>管理工作流 <Icon name="down" size={15}/></summary>
    <div className="wf-stack">
      <small>整個工作流</small>
      {actions.map(command=><button key={command} className={command==='workflow.cancel'?'wf-danger':''}
        onClick={()=>{close();edit(command);}}>{actionLabel(command)}</button>)}
    </div>
  </details>;
}

function taskMoves(task,workflow) {
  if (finished(workflow)) return {};
  if (task.status==='pending' && task.claimable) return {in_progress:'task.claim'};
  if (task.status==='blocked') return {pending:'task.unblock'};
  if (task.status==='in_progress' && task.assignment && ['active','paused'].includes(workflow.status)) {
    const moves = {pending:'task.release', blocked:'task.block'};
    if (assignedToBoard(task) && !task.blocking_decision_ids.length) moves.completed = 'task.complete';
    return moves;
  }
  return {};
}

function TaskCard({summary,snapshot,showDecisions,edit,dragProps}) {
  const [opened,setOpened] = useState(false);
  const unmet = summary.dependencies.filter(id=>!snapshot.tasks.some(t=>t.id===id && t.status==='completed'));
  const blockers = snapshot.handoffs.filter(h=>h.task_id===summary.id).at(-1)?.handoff.blockers ?? [];
  const actor = summary.assignment?.actor?.subject_id;
  const caption = actor ? actor+' · 承接中' : summary.status==='completed' ? '檢視成果' :
    summary.status==='cancelled' ? '已取消' : summary.status==='blocked' ? '有阻礙' :
    !summary.plan_basis ? '等待工作計畫' :
    summary.claimable ? '可認領' : summary.ready ? (snapshot.workflow.status==='draft'?'工作流開始後可認領':'等待工作流恢復') : '尚未就緒';
  return <article className="wf-task">
    <button className="wf-task-open" onClick={()=>setOpened(true)} aria-haspopup="dialog"
        aria-label={summary.title} aria-expanded={opened} {...dragProps}>
      <span className="wf-between"><span className="wf-id">{summary.id}</span>
        <Icon name={dragProps.draggable?'grip':'right'} size={16}/></span>
      <strong>{summary.title}</strong>
      <span className="wf-row">
        <Icon name={actor?'user':summary.status==='completed'?'done':'clock'} size={15}/>{caption}
      </span>
      {unmet.length>0 && <span>尚待前置任務 · {unmet.join('、')}</span>}
      {summary.blocking_decision_ids.length>0 && <span className="wf-attention">等待決策 · {summary.blocking_decision_ids.join('、')}</span>}
      {blockers.length>0 && <span className="wf-attention">上次交接 · {blockers.join('、')}</span>}
    </button>
    {opened && <TaskDialog task={summary} snapshot={snapshot} showDecisions={showDecisions}
      edit={edit} close={()=>setOpened(false)}/>}
  </article>;
}

export function BackToWorkflows({productId}) {
  return <button type="button" className="wf-back" title="返回此產品的工作流清單"
    onClick={()=>writeUrlState({board:'workflows',productId})}>
    <Icon name="back" size={16}/>返回工作流
  </button>;
}

function TaskDialog({task,snapshot,showDecisions,edit,close}) {
  const [detail,setDetail] = useState(null);
  const [fault,setFault] = useState('');
  useEffect(()=>{
    const controller = new AbortController();
    readTask(snapshot,task,controller.signal)
      .then(value=>{if (!controller.signal.aborted) setDetail(value);})
      .catch(error=>{if (!controller.signal.aborted) setFault(error.message);});
    return ()=>controller.abort();
  },[snapshot,task]);

  const {workflow} = snapshot;
  const decisionIds = task.blocking_decision_ids;
  const active = !['completed','cancelled'].includes(task.status) && !finished(workflow);
  const assigned = Boolean(task.assignment);
  const moves = taskMoves(task,workflow);
  const primary = assigned ? (assignedToBoard(task)?'task.progress':null) : moves.in_progress || moves.pending;
  function choose(command) {
    close();
    edit(command,command.startsWith('task.') ? {task,definition:detail.definition} : {});
  }
  return <Dialog title={task.title} onDismiss={close}>
    <div className="wf-stack wf-task-detail">
      <div className="wf-row">
        <BackToWorkflows productId={snapshot.workflow_ref.project_id}/>
        <span className="wf-pill" data-stage={task.status}>{TASK_BOARD_COLUMNS.find(c=>c.key===task.status)?.label || statusLabel(task.status)}</span>
        <small>{workflow.title} / {task.id}</small>
        {assigned && <small>承接人 · {task.assignment.actor.subject_id}</small>}
      </div>
      {fault && <p role="alert">{fault}</p>}
      {!detail && !fault && <p role="status">正在讀取任務…</p>}
      {detail && <>
        <p>{detail.definition.description}</p>
        <div>
          <h3>完成條件</h3>
          <ul>{detail.definition.completion_criteria.map((c,i)=><li key={i}>{c}</li>)}</ul>
        </div>
        {decisionIds.length>0 && <button onClick={showDecisions}>檢視待決事項 · {decisionIds.join('、')}</button>}
        <Artifacts items={detail.definition.inputs} workflowRef={snapshot.workflow_ref}/>
        {detail.progress && <div className="wf-panel">
          <h3>最新進度</h3>
          <small>{detail.progress.actor.subject_id} · {formatDateTime(detail.progress.at)}</small>
          <p>{detail.progress.summary}</p>
        </div>}
        {detail.result && <><h3>成果</h3><p>{detail.result.summary}</p>
          {detail.result.criterion_results.map(c=><p key={c.criterion_index}>{c.explanation}</p>)}
          <Artifacts items={detail.result.artifacts} workflowRef={snapshot.workflow_ref}/>
          {detail.result.evidence.map(e=><Evidence key={e.id} record={e} workflowRef={snapshot.workflow_ref}/>)}
          {!detail.result.evidence.length && <p>尚無任務成果證據。</p>}
          {detail.result.limitations.length>0 && <p>限制 · {detail.result.limitations.join('、')}</p>}</>}
        <details className="wf-disclosure">
          <summary><Icon name="right" size={15}/>任務範圍與依據</summary>
          <small>任務定義第 {task.definition_revision} 版</small>
          <p>{detail.definition.scope.included}</p>
          {detail.definition.scope.excluded && <p>排除 · {detail.definition.scope.excluded}</p>}
          {detail.definition.plan_basis ? <DocumentReader workflowRef={snapshot.workflow_ref} documentRef={detail.definition.plan_basis}
            caption={'依據計畫 · 第 '+detail.definition.plan_basis.revision+' 版'}/> : <p>尚無工作計畫。</p>}
        </details>
        {active && workflow.status==='draft' && <p className="wf-guidance">{workflow.plan ?
          '這項任務屬於「'+workflow.title+'」。工作流開始後，才能認領就緒的任務。' :
          '請先為「'+workflow.title+'」補上工作計畫，開始工作流後才能認領任務。'}</p>}
        {active && workflow.status==='paused' && !assigned && <p className="wf-guidance">目前工作流已暫停，恢復後即可認領就緒的任務。</p>}
        {active && edit && <div className="wf-task-actions">
          {primary && <button className="primary" onClick={()=>choose(primary)}>{actionLabel(primary)}</button>}
          {moves.completed && <button onClick={()=>choose(moves.completed)}>提交任務成果</button>}
          {workflow.status==='draft' && !workflow.plan && <button className="primary" onClick={()=>choose('plan.revise')}>編寫工作計畫</button>}
          {workflow.status==='draft' && canStart(snapshot) && <button className="primary" onClick={()=>choose('workflow.start')}>開始工作流</button>}
          {workflow.status==='paused' && !assigned && <button onClick={()=>choose('workflow.resume')}>恢復工作流</button>}
          <details className="wf-disclosure">
            <summary><Icon name="right" size={15}/>其他任務操作</summary>
            <div className="wf-row">
              {assigned && <button onClick={()=>choose('task.release')}>交接並釋出任務</button>}
              {assigned && <button onClick={()=>choose('task.block')}>記錄阻礙並交接</button>}
              <button className="wf-danger" onClick={()=>choose('task.cancel')}>取消任務</button>
            </div>
          </details>
        </div>}
      </>}
    </div>
  </Dialog>;
}

const dropHints = {
  'task.claim':'放開即可認領',
  'task.release':'填寫交接後釋出',
  'task.block':'記錄阻礙與交接',
  'task.unblock':'說明如何解除阻礙',
  'task.complete':'填寫任務成果'
};

function useTaskDrag(snapshot,edit,claim,locked) {
  const [drag,setDrag] = useState(null);
  const [over,setOver] = useState(null);
  const [error,setError] = useState('');
  const editable = Boolean(edit) && !locked;
  const moves = useMemo(()=>{
    const available = new Map();
    if (editable) for (const task of snapshot.tasks) {
      const targets = taskMoves(task,snapshot.workflow);
      if (Object.keys(targets).length) available.set(task,targets);
    }
    return available;
  },[snapshot,editable]);
  const targets = moves.get(drag);

  function resetDrag() {
    setDrag(null);
    setOver(null);
  }
  function dragProps(task) {
    if (!moves.has(task)) return {draggable:false};
    return {
      draggable:true, 'data-dragging':drag===task || undefined,
      title:task.claimable?'拖到「進行中」即可認領':'拖曳變更狀態，或點選查看詳情',
      onDragStart(event) {
        event.dataTransfer.effectAllowed = 'move';
        // Keep the task and revision in this board. Never take an ID from an external drop.
        event.dataTransfer.setData('application/x-workflow-task','move');
        setDrag(task);
      },
      onDragEnd:resetDrag
    };
  }
  function dropProps(key) {
    const command = targets?.[key];
    if (!command) return {};
    return {
      'data-drop':over===key?'over':'available',
      onDragOver(event) {
        event.preventDefault();
        event.dataTransfer.dropEffect = 'move';
        if (over!==key) setOver(key);
      },
      onDragLeave(event) {
        if (!event.currentTarget.contains(event.relatedTarget)) setOver(null);
      },
      async onDrop(event) {
        event.preventDefault();
        resetDrag();
        setError('');
        if (command!=='task.claim') {
          edit(command,{task:drag});
          return;
        }
        try {
          if (!await claim(drag)) setError('未確認認領結果，請重新讀取工作流。');
        } catch (e) {setError('無法認領「'+drag.title+'」。'+e.message);}
      }
    };
  }
  return {dragProps,dropProps,targets,error,canDrag:moves.size>0};
}

function TaskBoard({snapshot,showDecisions,edit,updatedTask,claim,locked}) {
  const lanes = useRef(new Map());
  const {dragProps,dropProps,targets,error,canDrag} = useTaskDrag(snapshot,edit,claim,locked);
  useLayoutEffect(()=>{
    const status = snapshot.tasks.find(t=>t.id===updatedTask)?.status;
    const lane = lanes.current.get(status);
    if (!lane) return;
    // Keep the affected lane visible on narrow screens without scrolling the page.
    const board = lane.parentElement;
    if (board.scrollWidth>board.clientWidth)
      board.scrollLeft += lane.getBoundingClientRect().left - board.getBoundingClientRect().left;
  },[snapshot,updatedTask]);
  const known = new Set(TASK_BOARD_COLUMNS.map(column=>column.key));
  const additional = [...new Set(snapshot.tasks.map(t=>t.status).filter(s=>!known.has(s)))];
  const groups = [...TASK_BOARD_COLUMNS,...additional.map(key=>({key,label:statusLabel(key),icon:'close'}))];
  const completed = snapshot.tasks.filter(t=>t.status==='completed').length;
  function jump(key) {
    const lane = lanes.current.get(key);
    lane.scrollIntoView({block:'nearest', inline:'start'});
    lane.focus({preventScroll:true});
  }
  return <>
    <div className="wf-between">
      <div className="wf-row">
        <h3>任務看板</h3>
        {snapshot.workflow.plan && <DocumentReader workflowRef={snapshot.workflow_ref} documentRef={snapshot.workflow.plan}
          label={'查看計畫 · 第 '+snapshot.workflow.plan.revision+' 版'}/>}
        {edit && snapshot.workflow.plan && !finished(snapshot.workflow) &&
          <button className="wf-link" onClick={()=>edit('plan.revise')}>編輯計畫</button>}
        {edit && !snapshot.workflow.plan && snapshot.workflow.status==='draft' &&
          (snapshot.handoffs.length>0 || snapshot.decisions.some(d=>d.status==='pending')) &&
          <button className="wf-link" onClick={()=>edit('plan.revise')}>編寫計畫</button>}
      </div>
      <div className="wf-row">
        {snapshot.tasks.length>0 && <progress aria-label="任務進度" value={completed} max={snapshot.tasks.length}/>}
        <small>完成 {completed} / {snapshot.tasks.length}</small>
        {canDrag && <small className="wf-move-hint"><Icon name="grip" size={15}/>拖曳卡片變更狀態</small>}
      </div>
    </div>
    {error && <p role="alert">{error}</p>}
    <div className="wf-jump">
      {groups.map(g=><button key={g.key} onClick={()=>jump(g.key)} {...dropProps(g.key)}><Icon name={g.icon} size={13}/>{g.label}</button>)}
    </div>
    <div className="wf-lanes" role="region" aria-label="執行任務看板" tabIndex={0}>
      {groups.map(({key,label,icon})=>{
        const tasks = snapshot.tasks.filter(t=>t.status===key);
        return <section key={key} data-stage={key} className="wf-lane" tabIndex={-1} aria-label={label} {...dropProps(key)}
            ref={element=>{lanes.current.set(key,element);}}>
          <div className="wf-lane-head">
            <h4 className="wf-row"><Icon name={icon} size={17}/>{label}<span className="wf-count">{tasks.length}</span></h4>
            {key==='pending' && edit && !finished(snapshot.workflow) &&
              <button aria-label="新增任務" title="新增任務" aria-haspopup="dialog"
                onClick={()=>edit('plan.revise',{addTask:true})}><Icon name="plus" size={19}/></button>}
          </div>
          {targets?.[key] && <span className="wf-drop-hint">{dropHints[targets[key]]}</span>}
          {tasks.length===0 && <small>沒有任務</small>}
          {tasks.map(t=><TaskCard edit={edit} key={t.id} summary={t} dragProps={dragProps(t)} snapshot={snapshot} showDecisions={showDecisions}/>)}
        </section>;
      })}
    </div>
  </>;
}

function NextStep({snapshot,workflow,edit,open}) {
  const handoff = snapshot.handoffs.at(-1);
  const pending = snapshot.decisions.filter(d=>d.status==='pending');
  const blocked = snapshot.tasks.filter(t=>t.status==='blocked');
  const draft = workflow.status==='draft';
  const ready = canStart(snapshot);
  let title, detail, action;
  if (handoff) {
    title = handoff.handoff.next_step;
    detail = '交接時的阻礙 · '+(handoff.handoff.blockers.join('、') || '未記錄');
    action = {label:'查看交接',run:()=>open('交接紀錄')};
  } else if (pending.length) {
    title = pending.length===1 ? pending[0].question : '有 '+pending.length+' 個問題等待決策';
  } else if (blocked.length) {
    title = '有 '+blocked.length+' 個任務受阻';
    detail = blocked.map(t=>t.title).join('、');
    action = {label:'檢視任務',run:()=>open('執行任務')};
  } else if (draft) {
    const plan = snapshot.workflow.plan;
    if (!plan) {
      const hasTasks = snapshot.tasks.some(t=>t.status==='pending');
      title = hasTasks ? '任務已儲存，請補上工作計畫' : '開始工作流前，請準備工作計畫與任務';
      detail = hasTasks ? '用一份計畫說明整體做法與執行順序。儲存後，待開始的任務會沿用這份計畫。' :
        '可以先按「待開始」旁的 ＋ 新增任務，也可以先編寫工作計畫。';
      if (edit) action = {label:'編寫計畫',run:()=>edit('plan.revise')};
    } else {
      title = ready ? '計畫已就緒，可以開始工作流' : '已儲存計畫第 '+plan.revision+' 版';
      detail = ready ? '開始工作流後，把「待開始」的任務卡拖到「進行中」即可認領，也可以點開卡片操作。' :
        snapshot.tasks.length ? '目前沒有可承接的任務，請檢查前置任務或新增任務。' : '還沒有執行任務。新增第一項可承接的任務後，就能開始工作流。';
      if (edit) action = ready ? {label:'開始工作流',run:()=>edit('workflow.start')} :
        {label:snapshot.tasks.length?'規劃下一項任務':'新增第一項任務',run:()=>edit('plan.revise',{addTask:true})};
    }
  } else {
    return null;
  }
  if (pending.length) action = {label:'檢視待決事項',run:()=>open('決策與依據')};
  return <section className="wf-next">
    <FlightArt/>
    <div className="wf-flex">
      <div className="wf-row"><Icon name="flag" size={17}/>
        {handoff ? '下一步 · 最近交接 · '+formatDateTime(handoff.created_at) :
          pending.length ? '待決事項' : blocked.length ? '受阻任務' : '工作流草稿'}</div>
      <h2>{title}</h2>
      {detail && <p>{detail}</p>}
      {pending.length>0 && <p>目前有 {pending.length} 項待決，{blocked.length} 項任務受阻。</p>}
    </div>
    {action && <button className="primary" onClick={action.run}>{action.label} <Icon name="go" size={16}/></button>}
  </section>;
}

function Decision({decision,snapshot,edit}) {
  const [detail,setDetail] = useState(null);
  const [error,setError] = useState('');
  async function read() {
    if (detail) {setDetail(null);return;}
    setError('');
    try {setDetail(await sendCollaborationQuery({workflowRef:snapshot.workflow_ref,query:'decision.read',payload:{
      decision_id:decision.id,decision_revision:decision.revision,at_revision:snapshot.revision}}));}
    catch(e){setError(e.message);}
  }
  const state = {pending:'待決',decided:'已決定',waived:'已豁免'}[decision.status] || decision.status;
  return <div><button className="wf-fold" aria-expanded={Boolean(detail)} onClick={read}>
      <Icon name="right" size={15}/>{decision.id} · {decision.question} · {state}</button>
    {error && <p role="alert">{error}</p>}
    {detail && <div className="wf-stack wf-panel"><p>選項 · {detail.options.join('、')}</p><p>決定 · {detail.resolution?.value ?? (decision.status==='waived'?'已豁免':'尚無決定')}</p>
      {detail.resolution && <p>處置 · {detail.resolution.outcome}　理由 · {detail.resolution.reason}　決定者 · {detail.resolution.actor.subject_id}</p>}
      {documents(detail).map(d=><DocumentReader key={d.content_hash+d.document_id+d.revision} workflowRef={snapshot.workflow_ref} documentRef={d}/>)}
      {edit && decision.status==='pending' && !finished(snapshot.workflow) &&
        <button className="primary" onClick={()=>edit('decision.resolve',{decision})}>記錄決策</button>}</div>}</div>;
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
  return <section className="wf-panel wf-stack"><h3>目前關聯</h3>
    {workflow.pbis.map(p=><p className="wf-between" key={pbiSelectionKey(p)}><a href={url(p)}>{formatSavedPbiLabel(p)}</a>
      {canPlan && <button disabled={locked} onClick={()=>action('workflow.unlink',[p])}>解除關聯</button>}</p>)}
    {!workflow.pbis.length && <p>目前沒有關聯需求。</p>}
    {canPlan && choices.length>0 && <fieldset disabled={locked}><legend>關聯其他需求</legend>
      {choices.map(p=>{const key=pbiSelectionKey(p);return <label key={key}><input type="checkbox" checked={selected.includes(key)}
        onChange={e=>setSelected(prior=>e.target.checked?[...prior,key]:prior.filter(k=>k!==key))}/>{formatSavedPbiLabel(p)} · {toPbiSelectionPayload(p).source_version}</label>;})}
      <button disabled={!selected.length} onClick={()=>action('workflow.link',choices.filter(p=>selected.includes(pbiSelectionKey(p))))}>連結所選項目</button></fieldset>}
    <details><summary>建立與關聯歷史</summary>{workflow.history.map(e=><div key={e.revision}><p>r{e.revision} · {e.action} · {e.at}</p>
      {e.pbis.map(p=><p key={pbiSelectionKey(p)}><a href={url(p)}>{formatSavedPbiLabel(p)}</a> · {p.source_version}</p>)}</div>)}</details>
  </section>;
}

export function WorkflowDetail({productId,planningWorkflow,backlogItems=[],catalogItems=[],canPlan,pendingOp,onRunOperation,onRefreshPlanning}) {
  const workflowId = planningWorkflow.workflow_ref.workflow_id;
  const ref = useMemo(()=>buildWorkflowRef(workflowId,productId),[workflowId,productId]);
  const [context,setContext] = useState(null);
  const snapshot = context?.revision === planningWorkflow.revision ? context : null;
  const refreshing = useRef(false);
  const [fault,setFault] = useState('');
  const [attempt,setAttempt] = useState(0);
  const [tab,setTab] = useState('執行任務');
  const [dirty,setDirty] = useState(false);
  useEffect(()=>{
    const c = new AbortController();
    setFault('');setContext(null);
    loadWorkflowContext(ref,c.signal).then(value=>{
      if (c.signal.aborted) return;
      if (value.revision !== planningWorkflow.revision) {
        // Retry the pair once. A busy workflow must not cause an endless refresh loop.
        if (refreshing.current) {
          setFault('工作流版本已變更，請重新讀取工作流後再操作。');
          return;
        }
        refreshing.current = true;
        return onRefreshPlanning(c.signal).then(() => {
          if (!c.signal.aborted) setFault('工作流版本已變更，請重新讀取工作流後再操作。');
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
  const submit = op => onRunOperation(op,'已儲存工作流變更。');
  const [editor,setEditor] = useState(null);
  const [updatedTask,setUpdatedTask] = useState(null);
  const edit = canPlan ? (command,options={})=>{
    if (pendingOp || !leave()) return;
    if (dirty) setTab('執行任務');
    setEditor({command,...options,revision:snapshot.revision});
  } : null;
  async function update(command,payload,task=editor?.task) {
    const [message,destination] = savedAction(command,payload,snapshot.workflow.plan);
    const subject = task ? '「'+task.title+'」' : '';
    const ok = await onRunOperation(createCollaborationCommandRequest({workflowRef:ref,operationId:generateOperationId(),
      expectedRevision:snapshot.revision,command,payload}),subject+message+' 可在「'+destination+'」查看。',
      {keepPosition:Boolean(task) && destination==='執行任務'});
    if (ok) {
      setEditor(null);
      setUpdatedTask(task?.id || null);
      setTab(destination);
    }
    return ok;
  }
  useRecent('workflow', workflowId, planningWorkflow.title);

  function open(next) {
    if (next!==tab && leave()) setTab(next);
  }
  const tabs = [
    ['執行任務', snapshot?.tasks.length],
    ['關聯需求', planningWorkflow.pbis.length],
    ['交接紀錄'],
    ['決策與依據', snapshot?.decisions.filter(d=>d.status==='pending').length || null],
    ['審閱草稿']
  ];
  return <section className="wf-detail" aria-label="工作流詳情">
    <div className="wf-row wf-toolbar">
      <BackToWorkflows productId={productId}/>
      <div className="wf-row wf-metadata">
        <span className="wf-pill" data-stage={planningWorkflow.status}>{statusLabel(planningWorkflow.status)}</span>
        <details className="wf-disclosure">
          <summary><Icon name="right" size={15}/>工作流版本 {planningWorkflow.revision}</summary>
          <span className="wf-id">工作流 ID · {workflowId}</span>
        </details>
        <small>{formatDateTime(planningWorkflow.updated_at)} 更新</small>
      </div>
      <div className="wf-row wf-management">
        {snapshot && edit && !finished(snapshot.workflow) && <WorkMenu snapshot={snapshot} edit={edit}/>}
        <button onClick={async ()=>{if (leave()) {
          refreshing.current = false;
          setContext(null);
          await onRefreshPlanning();
          setAttempt(n=>n+1);
        }}} aria-label="重新讀取工作流" title="重新讀取工作流"><Icon name="refresh" size={16}/></button>
      </div>
    </div>
    <h1>{planningWorkflow.title}</h1>
    {fault && <p role="alert">{fault}</p>}
    {!fault && !snapshot && <p role="status">核對工作流版本中…</p>}
    {snapshot && <div key={snapshot.revision}>
      <p className="wf-lead">{snapshot.workflow.goal}</p>
      {snapshot.missing.map(m=><p key={m.kind+m.ref} role="status">{m.kind} · {m.ref} · {m.reason}</p>)}
      <NextStep snapshot={snapshot} workflow={planningWorkflow} edit={edit} open={open}/>
      <nav className="wf-tabs" aria-label="工作流詳情分頁">
        {tabs.map(([name,count])=><button aria-pressed={tab===name} key={name} aria-label={name} onClick={()=>open(name)}>
          {name}{count!=null && <span className="wf-count">{count}</span>}
        </button>)}
      </nav>
      <div className="wf-body">
        {tab==='執行任務' && <TaskBoard snapshot={snapshot} edit={edit} updatedTask={updatedTask} locked={Boolean(pendingOp)}
          claim={task=>update('task.claim',claimPayload(task),task)} showDecisions={()=>open('決策與依據')}/>}
        {tab==='關聯需求' && <WorkLinks workflow={planningWorkflow} productId={productId}
          available={[...backlogItems,...catalogItems]} canPlan={canPlan} locked={Boolean(pendingOp)} submit={submit}/>}
        {tab==='交接紀錄' && <div className="wf-stack">
          <div className="wf-between"><h3>交接與下一步</h3>
            {edit && <button onClick={()=>edit('handoff.record')}><Icon name="plus" size={15}/>新增交接</button>}</div>
          {!snapshot.handoffs.length && <p>尚無交接紀錄。</p>}
          {snapshot.handoffs.slice().reverse().map(({id,task_id,created_at,actor,handoff})=>
            <article className="wf-panel wf-stack" key={id}>
              <small>{formatDateTime(created_at)} · {actor.subject_id} · {task_id || '整個工作流'}</small>
              <h3>下一步 · {handoff.next_step}</h3>
              <p>已完成 · {handoff.completed}</p><p>待完成 · {handoff.remaining}</p>
              <p>阻礙 · {handoff.blockers.join('、') || '無'}</p><p>限制 · {handoff.limitations.join('、') || '無'}</p>
              <Artifacts items={handoff.artifact_refs} workflowRef={ref}/>
            </article>)}
          <div className="wf-between"><h3>檢查點</h3>
            {edit && <button onClick={()=>edit('checkpoint.append')}><Icon name="plus" size={15}/>新增檢查點</button>}</div>
          {!planningWorkflow.checkpoints?.length && <p>尚無檢查點。</p>}
          {(planningWorkflow.checkpoints||[]).map(c=><p key={c.id}>{c.observation} · {c.next_step}</p>)}
        </div>}
        {tab==='決策與依據' && <div className="wf-stack">
          <div className="wf-between"><h3>決策</h3>
            {edit && !finished(snapshot.workflow) &&
              <button onClick={()=>edit('decision.open')}>新增待決問題</button>}</div>
          {snapshot.decisions.length===0 ? <p>尚無決策。</p> :
            snapshot.decisions.map(d=><Decision edit={edit} key={d.id} decision={d} snapshot={snapshot}/>)}
          <h3>目標與範圍</h3>
          <p>{snapshot.workflow.goal}</p><p>包含 · {snapshot.workflow.scope.included}</p><p>排除 · {snapshot.workflow.scope.excluded || '未列出'}</p>
          {snapshot.workflow.external_work_refs.map((r,i)=><p key={i}>{r.original} · {r.availability} · {r.observed_at}</p>)}
          <div className="wf-between"><h3>文件</h3>
            {edit && <button onClick={()=>edit('document.append')}>新增文件版本</button>}</div>
          {documents([snapshot,planningWorkflow]).map(d=><DocumentReader key={d.content_hash+d.document_id+d.revision} workflowRef={ref} documentRef={d}/>)}
          <h3>工作證據</h3>
          {!planningWorkflow.evidence?.length && <p>尚無工作證據。</p>}
          {(planningWorkflow.evidence||[]).map(e=><Evidence key={e.id} record={e} workflowRef={ref}/>)}
          <p>工作階段終止 · 未知　人類接受成果 · 未知</p>
        </div>}
        {tab==='審閱草稿' && <ReviewDraftPanel snapshot={snapshot} onDirtyChange={setDirty}/>}
        {editor && canPlan && editor.revision===snapshot.revision && <WorkflowCommandForm
          snapshot={snapshot} locked={Boolean(pendingOp)} editor={editor} onDismiss={()=>setEditor(null)} run={update}/>}
      </div>
    </div>}
  </section>;
}
