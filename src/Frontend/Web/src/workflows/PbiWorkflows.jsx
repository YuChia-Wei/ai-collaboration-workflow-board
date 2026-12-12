import React, { useEffect, useState, useCallback, useMemo, useRef } from 'react';
import {
  getProductId,
  fetchProductPlanning,
  pbiMatchesItem,
  isExternalPbi,
  extractNativeId,
  extractNativeVersion,
  toPbiSelectionPayload,
  createPlanningOperationRequest,
  generateOperationId,
  statusLabel,
  formatDateTime,
  writeUrlState,
  workflowRefKey
} from './api';
import { Icon } from '../ui.jsx';
import { useWorkflowOperations } from './WorkflowOperations';

export function PbiWorkflows({ product, item, canPlan = false, onOpenWorkflow, onPlanningLoaded }) {
  const productId = getProductId(product);
  const [planning, setPlanning] = useState(null);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState('');
  const {pendingOp, submit} = useWorkflowOperations();
  const [opFeedback, setOpFeedback] = useState(null);
  const [quickTitle, setQuickTitle] = useState('');
  const [quickGoal, setQuickGoal] = useState('');
  const [showQuickCreate, setShowQuickCreate] = useState(false);

  const report = useRef(onPlanningLoaded);
  useEffect(() => {report.current = onPlanningLoaded;},[onPlanningLoaded]);

  const loadPlanning = useCallback(async (signal) => {
    if (!productId) return;
    setLoading(true);
    setLoadError('');
    try {
      const data = await fetchProductPlanning(productId, signal);
      if (!signal?.aborted) {
        setPlanning(data);
        report.current?.(data);
      }
    } catch (err) {
      if (!signal?.aborted) setLoadError(err?.message || '讀取產品規劃失敗');
    } finally {
      if (!signal?.aborted) setLoading(false);
    }
  }, [productId]);

  useEffect(() => {
    const controller = new AbortController();
    loadPlanning(controller.signal);
    return () => controller.abort();
  }, [loadPlanning]);

  const analysis = useMemo(() => {
    if (!planning || !item) {
      return {
        isExternal: isExternalPbi(item),
        inCurrentSource: false,
        currentSourceItem: null,
        linkedWorkflows: [],
        historyMatches: []
      };
    }
    const ext = isExternalPbi(item);
    const sourcePool = ext ? planning.catalog.pbis : planning.backlog.items;
    const currentSourceItem = sourcePool.find((entry) => pbiMatchesItem(entry, item)) || null;
    const inCurrentSource = Boolean(currentSourceItem);

    const linkedWorkflows = [];
    const historyMatches = [];

    for (const wf of planning.workflows) {
      const activeLink = (wf.pbis || []).find((p) => pbiMatchesItem(p, item));
      const historyEntries = (wf.history || []).filter((h) => {
        if (pbiMatchesItem(h, item)) return true;
        if (h?.pbi && pbiMatchesItem(h.pbi, item)) return true;
        if (Array.isArray(h?.pbis)) return h.pbis.some((p) => pbiMatchesItem(p, item));
        return false;
      });

      if (activeLink) {
        linkedWorkflows.push({ workflow: wf, savedLink: activeLink });
      }
      if (historyEntries.length > 0 || activeLink) {
        historyMatches.push({
          workflow: wf,
          savedLink: activeLink || null,
          historyEntries
        });
      }
    }

    return {
      isExternal: ext,
      inCurrentSource,
      currentSourceItem,
      linkedWorkflows,
      historyMatches
    };
  }, [planning, item]);

  const runOp = async (preparedOp, successMessage) => {
    setOpFeedback(null);
    const result = await submit(preparedOp, 'pbi');
    if (!result) return false;
    if (result.outcome === 'accepted') {
      setOpFeedback({ kind: 'success', text: successMessage, receipt: result.receipt });
      setShowQuickCreate(false);
      setQuickTitle('');
      setQuickGoal('');
      await loadPlanning();
      return true;
    }
    if (result.outcome === 'rejected') {
      setOpFeedback({
        kind: 'error',
        text: '未建立工作流，請重新讀取需求後再試。',
        errorCode: result.errorCode,
        receipt: result.receipt
      });
      return false;
    }
    return false;
  };

  const handleQuickCreate = async (e) => {
    e.preventDefault();
    if (!canPlan || pendingOp || !item) return;
    const sourceTarget = analysis.currentSourceItem || item;
    const wfId = generateOperationId('WF');
    const opId = generateOperationId('OP');
    const selection = toPbiSelectionPayload(sourceTarget, analysis.isExternal);
    const title = quickTitle.trim() || `處理 ${sourceTarget.title || '此需求'}`;
    const prepared = createPlanningOperationRequest({
      productId,
      workflowId: wfId,
      operationId: opId,
      body: {
        type: 'workflow.create',
        expectedRevision: 0,
        title,
        goal: quickGoal.trim() || '完成這項需求',
        pbis: [selection]
      }
    });
    await runOp(prepared, '已建立工作流草稿「'+title+'」並關聯此需求。');
  };

  const openWorkflow = (wfId) => {
    if (writeUrlState({ board: 'workflows', workflowId: wfId, productId, replace: false }) && typeof onOpenWorkflow === 'function') {
      onOpenWorkflow(wfId);
    }
  };

  if (!item) return <p>未指定需求。</p>;
  if (loadError) return <div role="alert">讀取關聯失敗，{loadError} <button onClick={()=>loadPlanning()}>重試讀取</button></div>;
  if (!planning) return <p role="status">正在讀取關聯工作流…</p>;
  if (!analysis.inCurrentSource && analysis.historyMatches.length === 0)
    return <p data-testid="pbi-not-found-in-product">此產品查無該項目。</p>;

  const displayItem = analysis.currentSourceItem || item;
  const locked = Boolean(pendingOp) || loading;
  const removed = analysis.historyMatches.filter(m=>!m.savedLink);
  return <section className="wf-related" data-testid="pbi-workflows">
    <div className="wf-between">
      <h3>關聯工作流 · {analysis.linkedWorkflows.length}</h3>
      <div className="wf-row">
        <button type="button" title="重新整理關聯工作流" aria-label="重新整理關聯工作流" onClick={()=>loadPlanning()} disabled={locked}>重讀</button>
        {canPlan && analysis.inCurrentSource &&
          <button type="button" className="primary" onClick={()=>setShowQuickCreate(v=>!v)} disabled={locked} aria-expanded={showQuickCreate}>
            <Icon name={showQuickCreate ? 'close' : 'plus'} size={16}/>{showQuickCreate ? '收起' : '建立工作流'}
          </button>}
      </div>
    </div>
    {analysis.isExternal ? <small>
      {displayItem.repository_id} #{displayItem.issue_number ?? displayItem.number ?? displayItem.issue_id}（Issue ID {displayItem.issue_id}）
      · 狀態：{displayItem.issue_state} {displayItem.project_status && '· Project '+displayItem.project_status}
      · 來源版本 {displayItem.source_version ?? displayItem.version ?? '無'} · {formatDateTime(displayItem.observed_at)}
    </small> : <details><summary>需求識別與版本</summary>
      {extractNativeId(displayItem)} · 版本 {extractNativeVersion(displayItem) || '無'}</details>}
    {opFeedback && <div role={opFeedback.kind === 'error' ? 'alert' : 'status'} className={opFeedback.kind === 'success' ? 'wf-receipt' : ''}>
      <strong>{opFeedback.text}</strong>
      {opFeedback.kind === 'success' && opFeedback.receipt &&
        <button type="button" className="wf-link" onClick={()=>openWorkflow(opFeedback.receipt.workflow_ref.workflow_id)}>
          開啟工作流 <Icon name="go" size={15}/>
        </button>}
      {(opFeedback.receipt || opFeedback.errorCode) && <details>
        <summary>操作明細</summary>
        {opFeedback.errorCode && <p>錯誤代碼 · {opFeedback.errorCode}</p>}
        {opFeedback.receipt && <p>操作 {opFeedback.receipt.operation_id} · 產品 {opFeedback.receipt.workflow_ref.project_id}
          {' · 工作流 '}{opFeedback.receipt.workflow_ref.workflow_id} · 修訂 {opFeedback.receipt.revision ?? opFeedback.receipt.current_revision ?? '未知'}</p>}
      </details>}
    </div>}
    {!analysis.inCurrentSource && <p className="wf-attention" data-testid="pbi-removed-from-source">
      本次來源{analysis.isExternal ? '觀察（'+planning.catalog.coverage+'）' : '待辦'}中沒有此項目。以下是選取時保存的版本與關聯歷史。
    </p>}
    {canPlan && analysis.inCurrentSource && showQuickCreate &&
      <form onSubmit={handleQuickCreate} className="wf-create">
        <h4>建立工作流草稿並關聯這張卡</h4>
        <label>工作流名稱<input placeholder="工作流名稱（選填）" maxLength={160} value={quickTitle} onChange={e=>setQuickTitle(e.target.value)}/></label>
        <label>工作流目標<textarea placeholder="工作流目標（選填）" value={quickGoal} onChange={e=>setQuickGoal(e.target.value)}/></label>
        <button type="submit" className="primary" disabled={locked}>送出建立並關聯</button>
      </form>}
    {!analysis.linkedWorkflows.length && <small>尚未關聯工作流。</small>}
    {analysis.linkedWorkflows.map(({workflow,savedLink})=>
      <div key={workflowRefKey(workflow.workflow_ref)}>
        <button type="button" className="wf-list-item" onClick={()=>openWorkflow(workflow.workflow_id)}>
          <strong className="wf-flex">{workflow.title || '未命名工作流'}</strong>
          <span className="wf-pill" data-stage={workflow.status}>{statusLabel(workflow.status)}</span>
          <Icon name="right" size={16}/>
        </button>
        <details><summary>選取快照與工作流版本</summary>
          {savedLink.title} · 來源版本 {savedLink.source_version} · 工作流 {workflow.workflow_id} · r{workflow.revision} · {formatDateTime(workflow.updated_at)}
        </details>
      </div>)}
    {removed.length>0 && <div>
      <h4>已解除關聯的工作流</h4>
      {removed.map(({workflow,historyEntries})=>{
        const latest = historyEntries.at(-1)?.pbis.find(p=>pbiMatchesItem(p,item));
        return <button type="button" className="wf-list-item" key={workflowRefKey(workflow.workflow_ref)} onClick={()=>openWorkflow(workflow.workflow_id)}>
          <span className="wf-flex"><strong>{workflow.title || '未命名工作流'}</strong>
            <small>歷史儲存版本：{latest?.source_version ?? '未知'}</small></span><Icon name="right" size={16}/>
        </button>;
      })}
    </div>}
  </section>;
}
