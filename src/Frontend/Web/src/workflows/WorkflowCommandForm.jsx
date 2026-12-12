import React, {useEffect, useRef, useState} from 'react';
import {Dialog} from '../ui.jsx';
import {claimPayload, readTask, sendCollaborationQuery, sha256Utf8} from './api.js';

const actions = new Map([
  ['plan.revise','編輯計畫','工作計畫說明整個工作流的做法與順序。每項任務的細節和完成條件請寫在任務卡上。'],
  ['task.claim','認領任務','認領後，這張卡會移到「進行中」，由你回報進度與提交成果。'],
  ['task.progress','回報進度','任務卡只顯示最近一次回報。儲存後會取代上一筆進度摘要。'],
  ['task.complete','提交任務成果','逐項說明如何達成完成條件，成果會保留在任務卡中。'],
  ['task.release','交接並釋出任務','寫下交接紀錄，讓其他人接手這項任務。'],
  ['task.block','記錄阻礙並交接','說明受阻原因，留下交接紀錄並釋出任務。'],
  ['task.unblock','解除阻礙','記錄解決方式，讓任務回到待開始。'],
  ['task.cancel','取消任務','這項任務會停止執行。已認領的任務需要留下交接紀錄。'],
  ['handoff.record','記錄交接','說明已完成的工作和下一步，保留目前的任務分工。'],
  ['checkpoint.append','新增檢查點','記下觀察與下一步，可在「交接紀錄」回顧。'],
  ['decision.open','提出決策','列出待決問題、可選方案和受到影響的任務。'],
  ['decision.resolve','記錄決策','記下待決問題的結果與理由。'],
  ['document.append','追加文件版本','在「決策與依據」新增參考資料或成果文件。'],
  ['workflow.start','開始工作流','工作流將進入執行中。把就緒的任務卡拖到「進行中」，或點開卡片認領任務。'],
  ['workflow.pause','暫停工作流','暫停接受新的認領，已認領的任務仍可回報。'],
  ['workflow.resume','恢復工作流','重新開放任務認領。'],
  ['workflow.complete','結束工作流','確認必要成果都已交付。結束後無法再修改計畫或任務。'],
  ['workflow.cancel','取消工作流','將一併取消未完成的任務。這項操作無法復原。'],
].map(([id,label,hint])=>[id,{label,hint}]));

export function actionLabel(command) { return actions.get(command).label; }

function suggestedId(snapshot) {
  const used = new Set(snapshot.tasks.map(t=>t.id));
  const requirements = new Set(snapshot.workflow.completion_requirements.map(r=>r.id));
  for (let index=1; ;index++) {
    const id = 'T-'+String(index).padStart(2,'0');
    if (!used.has(id) && !requirements.has('req-'+id)) return id;
  }
}

export function savedAction(command,data,previousPlan) {
  if (command==='plan.revise') {
    if (!Array.isArray(data.task_changes) || (data.plan!==null && !Number.isInteger(data.plan?.expected_document_revision)))
      throw new Error('請核對 JSON 中的計畫版次與任務變更清單。');
    const additions = data.task_changes.filter(change=>change?.kind==='add');
    const task = additions.length===1 && typeof additions[0].definition?.title==='string' ? '新增任務「'+additions[0].definition.title+'」' :
      additions.length ? '新增 '+additions.length+' 項任務' : data.task_changes.length ? '已更新任務' : '未新增任務';
    if (data.plan===null) {
      if (!additions.length || additions.length!==data.task_changes.length) throw new Error('請至少新增一項任務。');
      return ['已'+task+'。','執行任務'];
    }
    const plan = '已儲存計畫第 '+(data.plan.expected_document_revision+1)+' 版';
    if (!previousPlan && !data.task_changes.length && data.unaffected_task_ids?.length)
      return [plan+'，已套用至 '+data.unaffected_task_ids.length+' 項既有任務。','執行任務'];
    return [plan+'，'+task+'。','執行任務'];
  }
  if (command==='task.block' || command==='task.release')
    return [command==='task.block'?'已移至「受阻」，並儲存交接紀錄。':'已回到「待開始」，並儲存交接紀錄。','執行任務'];
  const tab = command.startsWith('decision.') || command==='document.append' ? '決策與依據' :
    data.handoff || command==='checkpoint.append' ? '交接紀錄' : '執行任務';
  return ['已'+actions.get(command).label+'。',tab];
}

export function WorkflowCommandForm({snapshot, locked, run, editor, onDismiss}) {
  const {command,task,decision,addTask:initialAddTask=false} = editor;
  const [definition,setDefinition] = useState(editor.definition);
  const loadingCriteria = command==='task.complete' && !definition;
  const [dirty,setDirty] = useState(false);
  const [fault,setFault] = useState('');
  const [raw,setRaw] = useState(null);
  const [jsonError,setJsonError] = useState('');
  const [busy,setBusy] = useState(false);
  const [addTask,setAddTask] = useState(initialAddTask);
  const formRef = useRef(null);
  const {workflow,workflow_ref} = snapshot;
  const priorPlan = workflow.plan;
  const planning = command==='plan.revise';
  const taskOnly = planning && initialAddTask;
  const writesPlan = planning && !taskOnly;
  const openTasks = snapshot.tasks.filter(t=>!['completed','cancelled'].includes(t.status));
  const bindsDraftTasks = writesPlan && !priorPlan && openTasks.length>0;
  const [planContent,setPlanContent] = useState('');
  const [loadingPlan,setLoadingPlan] = useState(writesPlan && Boolean(priorPlan));
  const proposal = planning ? suggestedId(snapshot) : '';
  const action = actions.get(command);
  const title = planning ? (initialAddTask?'新增任務':priorPlan?'編輯計畫':'編寫計畫') : action.label;
  const submitLabel = taskOnly ? '建立任務' : planning ? (addTask?'儲存計畫並新增任務':'儲存計畫') :
    command.startsWith('workflow.') || command==='task.claim' || command==='task.cancel' ? '確認'+title : title;
  const target = task ? task.id+' · '+task.title : decision ? decision.id+' · '+decision.question : null;

  // The dialog first opens while the plan or the completion criteria are still loading.
  useEffect(()=>{
    if (loadingPlan || loadingCriteria) return;
    if (writesPlan && priorPlan || command==='task.complete' && !editor.definition)
      formRef.current?.querySelector('input:enabled,textarea:enabled')?.focus({preventScroll:true});
  },[loadingPlan,loadingCriteria,writesPlan,priorPlan,command,editor.definition]);

  // A drop on Done bypasses the detail dialog. Read criteria at the card's exact revision.
  useEffect(()=>{
    if (!loadingCriteria) return;
    const controller = new AbortController();
    readTask(snapshot,task,controller.signal)
      .then(data=>{if (!controller.signal.aborted) setDefinition(data.definition);})
      .catch(e=>{if (!controller.signal.aborted) setFault('無法讀取完成條件，請重新讀取工作流。'+e.message);});
    return ()=>controller.abort();
  },[loadingCriteria,snapshot,task]);

  useEffect(()=>{
    if (!dirty || locked) return;
    function warn(e) {e.preventDefault();e.returnValue='';}
    function guard(e) {
      if (!e.defaultPrevented && !window.confirm('捨棄尚未儲存的工作內容？')) e.preventDefault();
    }
    function navigate(e) {
      if (e.cancelable && e.destination.sameDocument && (e.navigationType==='traverse' || e.hashChange)) guard(e);
    }
    window.addEventListener('beforeunload',warn);
    window.addEventListener('board:before-navigation',guard);
    window.navigation?.addEventListener('navigate',navigate);
    return ()=>{
      window.removeEventListener('beforeunload',warn);
      window.removeEventListener('board:before-navigation',guard);
      window.navigation?.removeEventListener('navigate',navigate);
    };
  },[dirty,locked]);

  useEffect(() => {
    if (!writesPlan || !priorPlan) return;
    const controller = new AbortController();
    sendCollaborationQuery({workflowRef:workflow_ref,query:'document.read',payload:{document_ref:priorPlan},signal:controller.signal})
      .then(data => {if (!controller.signal.aborted) {setPlanContent(data.content);setLoadingPlan(false);}})
      .catch(e => {if (!controller.signal.aborted) setFault('無法載入目前計畫，請重新讀取工作流。'+e.message);});
    return () => controller.abort();
  },[writesPlan,priorPlan,workflow_ref]);
  const field = (name,label,options={}) => <label>{label}<input name={name} required {...options}/></label>;
  const longField = (name,label,required=true) => <label>{label}<textarea name={name} required={required}/></label>;
  const needsHandoff = ['handoff.record','task.release','task.block'].includes(command) || command === 'task.cancel' && task?.assignment;

  async function payload(form,preview) {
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
        const content = planContent;
        const ref = taskOnly ? priorPlan : {document_id:priorPlan?.document_id || 'plan', revision:(priorPlan?.revision || 0)+1, content_hash:await sha256Utf8(content)};
        const id = addTask ? text('id') || proposal : '';
        const required = addTask && (mustRequire || form.has('required'));
        if (writesPlan && !preview && !content.trim()) throw new Error('請填寫工作計畫。');
        if (!preview && addTask) {
          if (!text('title') || !text('description') || !lines('criteria').length)
            throw new Error('請填寫任務名稱、說明和至少一項完成條件。');
          if (text('description').length>8000 || lines('criteria').length>32 || lines('criteria').some(c=>c.length>1000))
            throw new Error('任務說明最多 8000 字，完成條件最多 32 項，每項最多 1000 字。');
          if (!/^[A-Za-z0-9][A-Za-z0-9._-]{0,159}$/.test(id) || ['prototype','constructor'].includes(id))
            throw new Error('請以英數開頭，任務 ID 可含英數、點、底線及連字號，或留空自動編號。');
          if (required && id.length>156) throw new Error('列為必要交付的任務 ID 最多 156 字。');
          if (snapshot.tasks.some(t=>t.id===id) || (required && workflow.completion_requirements.some(r=>r.id==='req-'+id)))
            throw new Error('這個任務或交付編號已使用，請改用其他 ID 或留空自動編號。');
        }
        const definition = {id,title:text('title'),description:text('description'),scope:workflow.scope,
          completion_criteria:lines('criteria'),dependencies:form.getAll('dependency'),plan_basis:ref,inputs:[],expected_artifacts:[],decision_ids:[],workstream:null};
        return {plan:taskOnly ? null : {document_id:ref.document_id,expected_document_revision:ref.revision-1,content},
          execution_impact:addTask || bindsDraftTasks?'declared':'none',
          task_changes:addTask?[{kind:'add',definition}]:[],unaffected_task_ids:openTasks.map(t=>t.id),
          decision_dispositions:[],completion_requirements:[...workflow.completion_requirements,...(required ? [{id:'req-'+id,description:definition.title,task_ids:[id],document_refs:[]}]:[])],
          requirement_dispositions:workflow.requirement_dispositions};
      }
      case 'document.append': return {document:{document_id:text('id'),expected_document_revision:Number(form.get('revision')),content:String(form.get('content'))},purpose:text('purpose')};
        case 'task.claim': return claimPayload(task);
      case 'task.progress': return {task_id:task.id,assignment,summary:text('summary'),evidence:[]};
      case 'task.release': return {task_id:task.id,assignment,handoff:handoff()};
      case 'task.block': return {task_id:task.id,assignment,handoff:handoff(),reason:text('reason')};
      case 'task.unblock': return {task_id:task.id,resolution:text('reason')};
      case 'task.cancel': return {task_id:task.id,assignment,handoff:assignment ? handoff() : null,reason:text('reason')};
      case 'task.complete': {
        const explanations = definition.completion_criteria.map((_,i)=>text('criterion-'+i));
        if (!preview && explanations.some(value=>!value)) throw new Error('請逐項說明完成條件的成果。');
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

  async function prepare(preview=false) {
    if (busy || locked || loadingPlan || loadingCriteria) return;
    setFault('');
    const form = new FormData(formRef.current);
    setBusy(true);
    try {
      const data = await payload(form,preview);
      if (preview) {
        setRaw(JSON.stringify(data,null,2));
        setJsonError('');
      } else if (!await run(command,data)) setFault('尚未儲存，請核對內容與工作流版次。');
    } catch (error) {setFault(error.message);}
    finally {setBusy(false);}
  }

  async function sendJson() {
    let data;
    try {
      data = JSON.parse(raw);
      if (!data || Array.isArray(data) || typeof data!=='object') throw new Error();
    } catch {setJsonError('請輸入有效的 JSON 物件。');return;}
    if (taskOnly && data.plan!==null) {
      setJsonError('新增任務不會更改工作計畫。請保持 plan 為 null，或另開計畫編輯。');return;
    }
    if ((task && data.task_id!==task.id) || (decision && data.decision_id!==decision.id)) {
      setJsonError('操作對象與目前選取的項目不符，請先回到對應項目。');return;
    }
    const draft = raw;
    setRaw(null);
    setBusy(true);
    setFault('');
    try {
      if (!await run(command,data)) {
        setRaw(draft);
        setJsonError('未儲存，請核對命令內容與工作流版次。');
      }
    } catch (error) {setRaw(draft);setJsonError(error.message);}
    finally {setBusy(false);}
  }

  const mustRequire = !workflow.completion_requirements.length;
  return <>
    <Dialog title={title} locked={locked || busy} onDismiss={onDismiss} confirmEdits>
      <section className="wf-command wf-stack">
        <div className="wf-context">
          <small>工作流 · {workflow.title}</small>
          {target && <strong>{target}</strong>}
          <p>{taskOnly ? (priorPlan ? '這張卡會沿用第 '+priorPlan.revision+' 版工作計畫。' :
            '可以先建立任務卡。開始工作流前，請補上工作計畫。') : action.hint}</p>
          {writesPlan && priorPlan && <small>目前計畫第 {priorPlan.revision} 版，儲存後會建立第 {priorPlan.revision+1} 版。</small>}
          {bindsDraftTasks && <small>儲存後，已有的 {openTasks.length} 項未結束任務會以這份計畫為依據。</small>}
        </div>
        {loadingCriteria ? (fault ? <p role="alert">{fault}</p> : <p role="status">正在讀取完成條件…</p>) :
        <form ref={formRef} onSubmit={e=>{e.preventDefault();prepare();}} onChange={()=>{setDirty(true);setFault('');}}>
          <fieldset disabled={locked || busy || loadingPlan}>
            {planning && <>
              {writesPlan && <label>工作計畫<textarea name="content" required rows={4} value={planContent}
                placeholder={loadingPlan?'讀取計畫中…':'這份工作要達成什麼？打算怎麼做？'} onChange={e=>setPlanContent(e.target.value)}/></label>}
              {writesPlan && <div className="wf-task-choice">
                <label><input type="checkbox" checked={addTask} onChange={e=>{
                  if (!e.target.checked) {
                    const fields = new FormData(formRef.current);
                    if (['title','id','description','criteria','dependency'].some(name=>fields.get(name)) &&
                        !window.confirm('捨棄填寫的任務內容，改為只儲存計畫？')) return;
                  }
                  setAddTask(e.target.checked);
                }}/>同時新增一項執行任務</label>
                {addTask ? <small>儲存後會在看板新增一張任務卡。</small> :
                  !bindsDraftTasks && <small>目前只會儲存計畫，不會新增任務。</small>}
              </div>}
              {addTask && <div className="wf-stack">
                  <div className="wf-task-name">
                    {field('title','任務名稱',{maxLength:160})}
                    {field('id','任務 ID（選填）',{required:false,placeholder:'自動編號 '+proposal,maxLength:160})}
                  </div>
                  {longField('description','任務說明')}
                  {longField('criteria','完成條件（每行一項）')}
                  {snapshot.tasks.map(t=><label key={t.id}><input type="checkbox" name="dependency" value={t.id}/>前置任務 · {t.title}</label>)}
                  {mustRequire ? <small>第一項任務會列為必要交付，完成後才能結束工作流。</small> :
                    <label><input type="checkbox" name="required" defaultChecked/>將新任務列為必要交付</label>}
              </div>}
            </>}
            {command==='document.append' && <>{field('id','文件 ID')}{field('revision','目前文件版次',{type:'number',min:0,defaultValue:0})}
              <label>用途<select name="purpose"><option value="supporting">參考資料</option><option value="result">成果</option></select></label>{longField('content','文件原文')}</>}
            {['task.progress','task.complete','workflow.complete'].includes(command) && longField('summary','成果或進度摘要')}
            {command==='task.complete' && <>
              {definition.completion_criteria.map((item,i)=>
                <label key={i}>完成條件 {i+1} · {item}<textarea name={'criterion-'+i} required/></label>)}
              {longField('limitations','已知限制（每行一項）',false)}
            </>}
            {['workflow.pause','workflow.cancel','task.block','task.cancel','task.unblock','decision.resolve'].includes(command) && field('reason','原因或處置')}
            {command==='workflow.cancel' && longField('remaining','尚未完成的工作')}
            {command==='handoff.record' && <label>關聯任務<select name="associated"><option value="">整個工作流</option>{snapshot.tasks.map(t=><option value={t.id} key={t.id}>{t.title}</option>)}</select></label>}
            {needsHandoff && <>{longField('completed','已完成')}{longField('remaining','待完成')}{field('nextStep','下一步')}{longField('blockers','阻礙（每行一項）',false)}{longField('limitations','限制（每行一項）',false)}</>}
            {command==='checkpoint.append' && <>{longField('observation','觀察結果')}{field('nextStep','下一步')}</>}
            {command==='decision.open' && <>{field('id','決策 ID')}{field('question','待決問題')}{longField('options','選項（每行一個）')}
              <label>決定者<select name="decider"><option value="subject">指定協作者</option><option value="human">可信人員</option></select></label>
              {field('subject','協作者 ID',{defaultValue:'local-owner',required:false})}
              {snapshot.tasks.map(t=><label key={t.id}><input type="checkbox" name="blocked" value={t.id}/>阻擋 · {t.title}</label>)}
              <label><input type="checkbox" name="closure"/>阻擋結案</label></>}
            {command==='decision.resolve' && <><label>處置<select name="outcome"><option value="decided">決定</option><option value="waived">豁免</option></select></label>{field('value','決定內容',{required:false})}</>}
            {fault && <p role="alert">{fault}</p>}
            <div className="wf-between">
              <button type="submit" className={command.endsWith(".cancel")?"wf-danger":"primary"}>{busy?"送出中…":submitLabel}</button>
              <button type="button" aria-haspopup="dialog" onClick={()=>prepare(true)}>進階 JSON</button>
            </div>
          </fieldset>
        </form>}
      </section>
    </Dialog>
    {raw!==null && <Dialog title={'進階 JSON · '+title} onDismiss={()=>setRaw(null)}>
      <p className="wf-json-note">可在此直接編輯並送出。返回表單會保留原本填寫的內容，捨棄視窗內的修改。</p>
      <label>命令內容 JSON<textarea aria-label="命令內容 JSON" rows={12} value={raw} spellCheck={false}
        onChange={e=>{setRaw(e.target.value);setJsonError('');}}/></label>
      {jsonError && <p role="alert">{jsonError}</p>}
      <div className="wf-between">
        <button type="button" onClick={()=>setRaw(null)}>返回表單</button>
        <button type="button" className="primary" disabled={busy || locked} onClick={sendJson}>送出這份 JSON</button>
      </div>
    </Dialog>}
  </>;
}
