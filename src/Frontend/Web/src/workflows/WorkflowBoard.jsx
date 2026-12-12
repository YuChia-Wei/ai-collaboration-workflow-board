import React, { useState, useEffect, useLayoutEffect, useCallback, useMemo, useRef } from 'react';
import {
  getProductId,
  fetchProductPlanning,
  createPlanningOperationRequest,
  generateOperationId,
  readUrlState,
  writeUrlState,
  coverageLabel,
  formatDateTime,
  extractNativeVersion,
  toPbiSelectionPayload,
  pbiSelectionKey,
  workflowRefKey
} from './api';
import { ProductOverview } from './ProductOverview';
import { PbiWorkflows } from './PbiWorkflows';
import { BackToWorkflows, WorkflowDetail } from './WorkflowDetail';
import { useWorkflowOperations } from './WorkflowOperations';

import { Icon } from '../ui.jsx';

function creating() {
  return new URLSearchParams(location.search).get('create') === '1';
}

const LIFECYCLE_GROUPS = [
  { key: 'active', label: '執行中', matches: ['active', 'running', 'in_progress', 'blocked'] },
  { key: 'draft', label: '草稿', matches: ['draft', 'planned', 'ready'] },
  { key: 'paused', label: '暫停', matches: ['paused'] },
  { key: 'completed', label: '已完成', matches: ['completed', 'done'] },
  { key: 'cancelled', label: '已取消', matches: ['cancelled', 'canceled', 'archived', 'terminated'] }
];

export function WorkflowBoard({ product, canPlan = false }) {
  const productId = getProductId(product);

  const [planning, setPlanning] = useState(null);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState('');

  const [selectedWorkflowId, setSelectedWorkflowId] = useState(() => {
    const url = readUrlState();
    return url.workflowId || '';
  });
  const previousWorkflow = useRef(selectedWorkflowId);
  const listHeading = useRef(null);
  useLayoutEffect(() => {
    if (previousWorkflow.current && !selectedWorkflowId && listHeading.current) {
      listHeading.current.focus({preventScroll:true});
      window.scrollTo(0,0);
    }
    previousWorkflow.current = selectedWorkflowId;
  }, [selectedWorkflowId]);

  const {pendingOp, submit} = useWorkflowOperations();
  const [lastReceiptInfo, setLastReceiptInfo] = useState(null);
  const [opError, setOpError] = useState('');
  const feedback = useRef(null);
  useEffect(()=>{
    if ((lastReceiptInfo && !lastReceiptInfo.keepPosition) || opError) feedback.current?.scrollIntoView({block:'nearest'});
  },[lastReceiptInfo,opError,selectedWorkflowId]);

  // Create workflow form state
  const [showCreateForm, setShowCreateForm] = useState(creating);
  const [createTitle, setCreateTitle] = useState('');
  const [createGoal, setCreateGoal] = useState('');
  const [selectedPbiKeys, setSelectedPbiKeys] = useState({});
  const [extGroupBy, setExtGroupBy] = useState('auto');

  const loadPlanning = useCallback(async (signal) => {
    if (!productId) return;
    setLoading(true);
    setLoadError('');
    try {
      const data = await fetchProductPlanning(productId, signal);
      if (!signal?.aborted) setPlanning(data);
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

  useEffect(() => {
    const syncFromUrl = () => {
      const url = readUrlState();
      setSelectedWorkflowId(url.workflowId || '');
      setShowCreateForm(creating());
    };
    window.addEventListener('popstate', syncFromUrl);
    window.addEventListener('hashchange', syncFromUrl);
    return () => {
      window.removeEventListener('popstate', syncFromUrl);
      window.removeEventListener('hashchange', syncFromUrl);
    };
  }, []);

  const selectWorkflow = (wfId) => {
    writeUrlState({
      board: 'workflows',
      workflowId: wfId || '',
      productId,
      replace: false
    });
  };

  const runOperation = async (preparedOp, successMessage, {keepPosition=false}={}) => {
    setOpError('');
    setLastReceiptInfo(null);
    const result = await submit(preparedOp, 'workflow');
    if (!result) return false;
    if (result.outcome === 'accepted') {
      setLastReceiptInfo({
        keepPosition,
        text: successMessage,
        operationId: preparedOp.operationId,
        revision: result.receipt.revision,
        workflowId: preparedOp.target.workflowId
      });
      await loadPlanning();
      if (preparedOp.openCreatedWorkflow) {
        setShowCreateForm(false);
        setCreateTitle('');
        setCreateGoal('');
        setSelectedPbiKeys({});
        selectWorkflow(preparedOp.target.workflowId);
      }
      return true;
    }
    if (result.outcome === 'rejected') {
      const message = '未儲存操作（'+result.errorCode+'），請重新讀取、核對內容後再送出。';
      if (preparedOp.method === 'POST') throw new Error(message);
      setOpError(message);
      return false;
    }
    return false;
  };

  const handleCreateWorkflow = async (e) => {
    e.preventDefault();
    if (!canPlan || pendingOp || !planning) return;
    const pbis = [];
    for (const item of [...planning.backlog.items,...planning.catalog.pbis])
      if (selectedPbiKeys[pbiSelectionKey(item)]) pbis.push(toPbiSelectionPayload(item));
    const wfId = generateOperationId('WF');
    const opId = generateOperationId('OP');
    const prepared = createPlanningOperationRequest({
      productId,
      workflowId: wfId,
      operationId: opId,
      body: {
        type: 'workflow.create',
        expectedRevision: 0,
        title: createTitle.trim(),
        goal: createGoal.trim(),
        pbis
      }
    });
    await runOperation({...prepared,openCreatedWorkflow:true}, '已建立工作流草稿，關聯 '+pbis.length+' 筆需求。');
  };

  const groupedCatalog = useMemo(() => {
    const items = planning?.catalog?.pbis ?? [];
    const hasProjectStatus = items.some((i) => i.project_status != null && i.project_status !== '');
    const useProject = extGroupBy === 'project_status' || (extGroupBy === 'auto' && hasProjectStatus);
    const groups = new Map();
    for (const item of items) {
      const label = useProject
        ? item.project_status || '未設定 Project 狀態'
        : item.issue_state;
      if (!groups.has(label)) groups.set(label, []);
      groups.get(label).push(item);
    }
    return { useProject, groups: Array.from(groups.entries()) };
  }, [planning, extGroupBy]);

  const locked = Boolean(pendingOp);
  const selectedWorkflow = useMemo(() => {
    if (!selectedWorkflowId || !planning) return null;
    return (
      planning.workflows.find(
        (wf) => String(wf.workflow_ref?.workflow_id ?? wf.workflow_id ?? '') === String(selectedWorkflowId)
      ) || null
    );
  }, [planning, selectedWorkflowId]);

  const groupedWorkflows = useMemo(() => {
    const workflows = planning?.workflows ?? [];
    const used = new Set();
    const cols = LIFECYCLE_GROUPS.map((g) => {
      const list = workflows.filter((wf) => {
        const st = String(wf.status ?? '').toLowerCase();
        const match = g.matches.includes(st);
        if (match) used.add(workflowRefKey(wf, productId));
        return match;
      });
      return { ...g, workflows: list };
    });
    const other = workflows.filter((wf) => !used.has(workflowRefKey(wf, productId)));
    if (other.length > 0) {
      cols.push({ key: 'other', label: '其他狀態', workflows: other });
    }
    return cols;
  }, [planning, productId]);


  function toggleCreate() {
    const url = new URL(location.href);
    if (showCreateForm) url.searchParams.delete('create');
    else url.searchParams.set('create', '1');
    window.history.replaceState(window.history.state, '', url);
    setShowCreateForm(!showCreateForm);
    setOpError('');
  }

  function selectPbi(item, checked) {
    const key = pbiSelectionKey(item);
    setSelectedPbiKeys(keys => ({...keys, [key]:checked}));
  }

  if (!productId) return <p>請先選擇一個產品。</p>;
  return <div className="wf-board" data-testid="workflow-board">
    {opError && <div ref={feedback} role="alert" data-testid="board-op-error">{opError}</div>}
    {lastReceiptInfo?.workflowId===selectedWorkflowId && <div ref={feedback} className="wf-receipt" role="status" data-testid="board-op-receipt">
      <details>
        <summary>{lastReceiptInfo.text}</summary>
        <p>操作 {lastReceiptInfo.operationId} · 產品 {productId} · 工作流 {lastReceiptInfo.workflowId} · 修訂 {lastReceiptInfo.revision}</p>
      </details>
    </div>}
    {loadError ? <div role="alert" className="wf-row">
          {selectedWorkflowId && <BackToWorkflows productId={productId}/>}
          {loadError} <button onClick={() => loadPlanning()}>重試</button>
        </div>
      : !planning ? <p role="status">正在讀取工作流…</p>
      : selectedWorkflowId && !selectedWorkflow ? <div role="alert" data-testid="wrong-product-or-missing-workflow">
          <BackToWorkflows productId={productId}/> 此產品查無這個工作流。
          <details><summary>查看工作流 ID</summary>{selectedWorkflowId}</details>
        </div>
      : selectedWorkflow ? <WorkflowDetail
          key={selectedWorkflowId}
          productId={productId}
          planningWorkflow={selectedWorkflow}
          backlogItems={planning.backlog.items}
          catalogItems={planning.catalog.pbis}
          canPlan={canPlan}
          pendingOp={pendingOp}
          onRunOperation={runOperation}
          onRefreshPlanning={loadPlanning}
        />
      : <>
        <div className="wf-between">
          <h1 tabIndex={-1} ref={listHeading}>工作流</h1>
          <div className="wf-row">
            <button disabled={locked || loading} onClick={() => {
              setSelectedPbiKeys({});
              loadPlanning();
            }}>{loading ? '正在讀取…' : '重新整理'}</button>
            {canPlan && <button className="primary" disabled={locked} onClick={toggleCreate} aria-expanded={showCreateForm}>
              <Icon name={showCreateForm ? 'close' : 'plus'} size={16}/>
              {showCreateForm ? '取消建立' : '建立工作流'}
            </button>}
          </div>
        </div>
        <p className="wf-lead">共 {planning.workflows.length} 個工作流。選擇工作流來規劃任務、追蹤執行進度與交接。</p>
        {canPlan && showCreateForm &&
          <form className="wf-create wf-panel" onSubmit={handleCreateWorkflow} data-testid="create-workflow-form">
            <h2>建立工作流草稿</h2>
            <label>工作流名稱<input required maxLength={160} value={createTitle} onChange={e=>setCreateTitle(e.target.value)} placeholder="例如，確認跨月預約規則"/></label>
            <label>工作流目標<textarea required rows={2} value={createGoal} onChange={e=>setCreateGoal(e.target.value)}/></label>
            <div>
              <h3>關聯需求</h3>
              <p className="wf-lead">可以多選，也可以先建立工作流，之後再補上關聯。重新整理會重設勾選。</p>
            </div>
            <div className="wf-picker">
              <section>
                <h4>產品需求 · {planning.backlog.items.length}</h4>
                {planning.backlog.items.length === 0 && <p>尚未建立需求。</p>}
                {planning.backlog.items.map(item=>
                  <label key={pbiSelectionKey(item)}>
                    <input type="checkbox" checked={Boolean(selectedPbiKeys[pbiSelectionKey(item)])} onChange={e=>selectPbi(item,e.target.checked)}/>
                    <span>{item.title}<small>版本 {extractNativeVersion(item)}</small></span>
                  </label>)}
              </section>
              <section>
                <div className="wf-between">
                  <h4>外部觀察</h4>
                  <select aria-label="建立工作流時的外部項目分組" value={extGroupBy} onChange={e=>setExtGroupBy(e.target.value)}>
                    <option value="auto">自動分組</option>
                    <option value="project_status">依 Project 狀態</option>
                    <option value="state">依 Issue 開關狀態</option>
                  </select>
                </div>
                <small>修訂 {planning.catalog.revision} · {coverageLabel(planning.catalog.coverage)} · {formatDateTime(planning.catalog.observed_at)}</small>
                {!planning.catalog.pbis.length && <p data-testid="catalog-empty-state">
                  {planning.catalog.coverage === 'complete' ? '已確認零筆外部項目。' : '目前沒有可選項目，尚未確認來源是否為空。'}
                </p>}
                {groupedCatalog.groups.map(([name,items])=>
                  <div key={name}>
                    <h4>{name}</h4>
                    {items.map(item=><label key={pbiSelectionKey(item)}>
                      <input type="checkbox" checked={Boolean(selectedPbiKeys[pbiSelectionKey(item)])} onChange={e=>selectPbi(item,e.target.checked)}/>
                      <span>{item.repository_id} #{item.issue_number ?? item.number ?? item.issue_id} {item.title}
                        <small>狀態：{item.issue_state} {item.project_status && '· '+item.project_status} · {item.source_version} · {formatDateTime(item.observed_at)}</small>
                      </span>
                    </label>)}
                  </div>)}
              </section>
            </div>
            <div className="wf-between">
              <small>已選取 {Object.values(selectedPbiKeys).filter(Boolean).length} 筆需求</small>
              <button className="primary" disabled={locked || loading || !createTitle.trim() || !createGoal.trim()}>建立工作流草稿</button>
            </div>
          </form>}
        {!planning.workflows.length && !showCreateForm &&
          <section className="wf-empty">
            <Icon name="board" size={32}/>
            <h2>還沒有工作流</h2>
            <p>{canPlan ? '可以從工作流目標開始，之後再關聯需求。' : '目前只有檢視權限。'}</p>
            <a href={'?board=scrum#'+encodeURIComponent(productId)}>前往需求看板 →</a>
          </section>}
        <div data-testid="workflow-board-columns">
          {groupedWorkflows.filter(g=>g.workflows.length).map(group=>
            <section key={group.key} className="wf-group" data-testid={'wf-col-'+group.key}>
              <h2>{group.label} <span className="wf-count">{group.workflows.length}</span></h2>
              <div className="wf-panel">
                {group.workflows.map(wf=>
                  <button type="button" className="wf-list-item" key={workflowRefKey(wf.workflow_ref)} onClick={()=>selectWorkflow(wf.workflow_id)}>
                    <span className="wf-flex">
                      <small>版本 {wf.revision} · {formatDateTime(wf.updated_at)}</small>
                      <strong>{wf.title || '未命名工作流'}</strong>
                      <small>關聯 {wf.pbis.length}　受阻 {wf.blocked_tasks}　待決 {wf.pending_decisions}</small>
                    </span>
                    {wf.pending_decisions > 0 && <span className="wf-attention">待決</span>}
                    <Icon name="right" size={16}/>
                  </button>)}
              </div>
            </section>)}
        </div>
      </>}
  </div>;
}

export { ProductOverview, PbiWorkflows };
