import React, {useEffect, useRef, useState} from 'react';
import {REVIEW_DRAFT_SCHEMA, sendCollaborationQuery} from './api.js';

export function downloadFile(content,name,type) {
  const url = URL.createObjectURL(new Blob([content],{type}));
  const a = document.createElement('a');
  a.href = url; a.download = name; a.click();
  setTimeout(()=>URL.revokeObjectURL(url), 1000);
}

export function ReviewDraftPanel({snapshot, onDirtyChange}) {
  const [filter,setFilter] = useState('all');
  const [selection,setSelection] = useState(null);
  const [detail,setDetail] = useState(null);
  const [error,setError] = useState('');
  const [reason,setReason] = useState('');
  const [outcome,setOutcome] = useState('');
  const [draft,setDraft] = useState(null);
  const editGeneration = useRef(0);
  const ref = snapshot.workflow_ref;
  const revision = snapshot.revision;
  const dirty = Boolean(reason || outcome || draft);
  const decisions = snapshot.decisions.filter(d=>d.status==='pending').map(d=>({kind:'decision',id:d.id,revision:d.revision,title:d.question}));
  const tasks = snapshot.tasks.filter(t=>t.status==='completed').map(t=>({kind:'task',id:t.id,revision:t.definition_revision,title:t.title}));
  const candidates = [...decisions,...tasks].filter(c=>filter==='all' || c.kind===filter);
  useEffect(()=>{onDirtyChange(dirty);return ()=>onDirtyChange(false);},[dirty,onDirtyChange]);
  useEffect(()=>{
    if (!dirty) return;
    function leave(e) {e.preventDefault();e.returnValue='';}
    function leaveBoard(e) {
      if (!window.confirm('捨棄未送出草稿並離開？取消會保留草稿。')) {e.preventDefault();return;}
      editGeneration.current++;
      setDraft(null);setReason('');setOutcome('');
    }
    function navigate(e) {
      if (e.cancelable && e.destination.sameDocument && (e.navigationType==='traverse' || e.hashChange) &&
          !window.confirm('捨棄未送出草稿並離開？取消會保留草稿。')) e.preventDefault();
    }
    window.addEventListener('beforeunload',leave);
    window.addEventListener('board:before-navigation',leaveBoard);
    window.navigation?.addEventListener('navigate',navigate);
    return ()=>{
      window.removeEventListener('beforeunload',leave);
      window.removeEventListener('board:before-navigation',leaveBoard);
      window.navigation?.removeEventListener('navigate',navigate);
    };
  },[dirty]);

  function change(next, nextFilter=filter) {
    if (dirty && !window.confirm('捨棄未送出草稿並切換？取消會保留草稿。')) return;
    editGeneration.current++;
    setSelection(next); setFilter(nextFilter);setDetail(null);setDraft(null);setReason('');setOutcome('');setError('');
  }
  async function read(target,signal) {
    const decision = target.kind==='decision';
    return sendCollaborationQuery({workflowRef:ref,query:decision?'decision.read':'task.read',signal,
      payload:decision?{decision_id:target.id,decision_revision:target.revision,at_revision:revision}:
        {task_id:target.id,definition_revision:target.revision,at_revision:revision}});
  }
  useEffect(()=>{
    if (!selection) return;
    const controller = new AbortController();
    read(selection,controller.signal).then(value=>{if (!controller.signal.aborted) setDetail(value);})
      .catch(e=>{if (!controller.signal.aborted) setError(e.message);});
    return ()=>controller.abort();
  },[selection,revision,ref]);
  const choices = selection?.kind==='decision' ? [['approve','建議核准'],['request_changes','要求修改／補充']]
    : [['accept','建議接受成果'],['request_changes','要求修改／補充']];
  async function confirm() {
    const generation = editGeneration.current;
    setError('');
    try {
      const checked = await read(selection);
      if (editGeneration.current !== generation) return;
      if ((checked.decision?.status ?? checked.summary?.status) !== (selection.kind==='decision'?'pending':'completed'))
        throw new Error('審閱對象狀態已變更。');
      setDraft({format:REVIEW_DRAFT_SCHEMA,status:'unsent',workflow_ref:ref,snapshot_revision:revision,
        target:{kind:selection.kind,id:selection.id,revision:selection.revision},
        basis:checked.decision?.basis ?? [checked.summary.plan_basis],proposed_outcome:outcome,reason:reason.trim()});
    } catch(e) {if (generation===editGeneration.current) {setError(e.message);setDraft(null);}}
  }
  function edit(set,value) {editGeneration.current++; set(value);setDraft(null);}
  return <section aria-label="審閱草稿"><h3>審閱草稿</h3>
    <label>對象類型<select value={filter} onChange={e=>change(null,e.target.value)}>
      <option value="all">全部</option><option value="decision">待決事項</option><option value="task">已完成任務</option>
    </select></label>
    {!candidates.length && <p>此快照沒有符合條件的審閱項目。</p>}
    {candidates.map(c=><button key={c.kind+c.id} onClick={()=>change(c)}>{c.title} · r{c.revision}</button>)}
    {error && <p role="alert">{error}</p>}
    {selection && detail && <div><h4>{selection.title}</h4>
      <p>{selection.id} · 目標版次 {selection.revision} · 工作流快照 {revision}</p>
      <pre>{JSON.stringify(detail.resolution ?? detail.result ?? detail.options,null,2)}</pre>
      <label>建議處置<select value={outcome} onChange={e=>edit(setOutcome,e.target.value)}>
        <option value="">選擇處置</option>{choices.map(([v,t])=><option value={v} key={v}>{t}</option>)}</select></label>
      <label>審閱意見<textarea maxLength={4000} value={reason} onChange={e=>edit(setReason,e.target.value)}/></label>
      <button disabled={!reason.trim() || reason.length>4000 || !choices.some(([v])=>v===outcome)} onClick={confirm}>確認審閱草稿</button>
    </div>}
    {draft && <section><h4>已確認的草稿</h4><pre>{JSON.stringify(draft,null,2)}</pre>
      <button onClick={()=>downloadFile(JSON.stringify(draft,null,2),'review-'+selection.id+'.json','application/json')}>下載未送出草稿</button>
      <button disabled>正式送出</button></section>}
  </section>;
}
