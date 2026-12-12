import React, { useState, useEffect, useCallback, useMemo } from 'react';
import {
  styles,
  getProductId,
  getProductName,
  fetchProductPlanning,
  createPlanningOperationRequest,
  sendPreparedOperation,
  generateOperationId,
  readUrlState,
  writeUrlState,
  permitBoardNavigation,
  statusLabel,
  coverageLabel,
  formatDateTime,
  extractNativeId,
  extractNativeVersion,
  toPbiSelectionPayload,
  pbiSelectionKey,
  workflowRefKey
} from './api';
import { ProductOverview } from './ProductOverview';
import { PbiWorkflows } from './PbiWorkflows';
import { WorkflowDetail } from './WorkflowDetail';

const LIFECYCLE_GROUPS = [
  { key: 'draft', label: '草稿 / 規劃中', matches: ['draft', 'planned', 'ready'] },
  { key: 'active', label: '執行中', matches: ['active', 'running', 'in_progress', 'blocked'] },
  { key: 'paused', label: '暫停', matches: ['paused'] },
  { key: 'completed', label: '已完成', matches: ['completed', 'done'] },
  { key: 'cancelled', label: '已取消 / 結束', matches: ['cancelled', 'canceled', 'archived', 'terminated'] }
];

export function WorkflowBoard({ product, canPlan = false, onSwitchBoard }) {
  const productId = getProductId(product);
  const productName = getProductName(product);

  const [planning, setPlanning] = useState(null);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState('');

  const [selectedWorkflowId, setSelectedWorkflowId] = useState(() => {
    const url = readUrlState();
    return url.workflowId || '';
  });

  // In-memory pending operation for exact retry and operation pause
  const [pendingOp, setPendingOp] = useState(null);
  const [lastReceiptInfo, setLastReceiptInfo] = useState(null);
  const [opError, setOpError] = useState('');

  // Create workflow form state
  const [showCreateForm, setShowCreateForm] = useState(false);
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

  const runOperation = async (preparedOp, successMessage) => {
    setPendingOp({ ...preparedOp, status: 'in_flight', message: '送出請求中，等待確認回條...' });
    setOpError('');
    const result = await sendPreparedOperation(preparedOp);
    if (result.outcome === 'accepted') {
      setPendingOp(null);
      setLastReceiptInfo({
        text: successMessage,
        operationId: preparedOp.operationId,
        revision: result.receipt?.revision ?? result.receipt?.workflow?.revision ?? null,
        scope: result.receipt?.scope ?? result.receipt?.workflow_ref ?? preparedOp.target,
        summary: result.receipt?.summary ?? successMessage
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
      setPendingOp(null);
      setOpError(`${result.message} [${result.errorCode}]。請重新整理查閱最新狀態後再送出新意圖。`);
      return false;
    }
    setPendingOp({
      ...preparedOp,
      status: 'ambiguous',
      errorCode: result.errorCode,
      message: result.message
    });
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
        title: createTitle.trim() || `新工作流程 ${wfId}`,
        goal: createGoal.trim() || '協作處理工作範圍',
        pbis
      }
    });
    await runOperation({...prepared,openCreatedWorkflow:true}, `已建立工作流程 ${wfId}（關聯 ${pbis.length} 筆 PBI）。`);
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

  if (!productId) {
    return <div style={styles.container}>請先選擇一個產品。</div>;
  }

  return (
    <div style={styles.container} data-testid="workflow-board">
      <nav style={{ ...styles.card, display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '8px' }} aria-label="看板導覽">
        <div>
          <strong>{productName}</strong>{' '}
          <span style={{ ...styles.mono, color: '#64748b' }}>#{productId}</span>
          {!canPlan && (
            <span style={{ ...styles.badge, marginLeft: '8px', backgroundColor: '#fef3c7', color: '#92400e' }}>
              唯讀權限
            </span>
          )}
        </div>
        <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
          <button
            type="button"
            style={styles.button}
            onClick={() => {
              if (writeUrlState({ board: 'scrum', workflowId: '', productId, replace: false })) onSwitchBoard?.('scrum');
            }}
          >
            Scrum Board
          </button>
          <button
            type="button"
            style={styles.primaryButton}
            aria-current="page"
            onClick={() => selectWorkflow('')}
          >
            Workflow Board（當前看板）
          </button>
          <button type="button" style={styles.button} onClick={() => {if (permitBoardNavigation()) loadPlanning();}} disabled={loading || locked}>
            {loading ? '載入中...' : '重新整理'}
          </button>
        </div>
      </nav>

      {pendingOp && (
        <div style={styles.warnBanner} data-testid="board-pending-operation">
          <div style={{ fontWeight: 600 }}>等待操作確認回條，本頁已暫停其他寫入操作</div>
          <div style={{ fontSize: '13px', marginTop: '4px' }}>
            Operation ID：<span style={styles.mono}>{pendingOp.operationId}</span> · {pendingOp.label}
          </div>
          <div style={{ fontSize: '13px', marginTop: '4px' }}>{pendingOp.message}</div>
          {pendingOp.status === 'ambiguous' && (
            <button
              type="button"
              style={{ ...styles.primaryButton, marginTop: '8px' }}
              onClick={() => runOperation(pendingOp, '重送相同請求已確認成功。')}
            >
              重送相同請求
            </button>
          )}
        </div>
      )}

      {opError && (
        <div style={styles.errorBanner} data-testid="board-op-error">
          {opError}
        </div>
      )}

      {lastReceiptInfo && (
        <div style={styles.successBanner} data-testid="board-op-receipt">
          <strong>{lastReceiptInfo.summary}</strong> · Operation ID:{' '}
          <span style={styles.mono}>{lastReceiptInfo.operationId}</span>
          {lastReceiptInfo.scope && <span> · 產品 {lastReceiptInfo.scope.project_id} · 工作 {lastReceiptInfo.scope.workflow_id}</span>}
          {lastReceiptInfo.revision != null ? ` · 修訂：${lastReceiptInfo.revision}` : ''}
        </div>
      )}

      {loadError ? (
        <div style={styles.errorBanner}>
          {loadError}
          <button type="button" style={{ ...styles.button, marginLeft: '10px' }} onClick={() => loadPlanning()}>
            重試
          </button>
        </div>
      ) : !planning ? (
        <div style={styles.card}>載入產品 Workflow 看板中...</div>
      ) : selectedWorkflowId && !selectedWorkflow ? (
        <div style={styles.warnBanner} data-testid="wrong-product-or-missing-workflow">
          <div>此產品查無工作（workflow ID: {selectedWorkflowId}）。</div>
          <button type="button" style={{ ...styles.button, marginTop: '8px' }} onClick={() => selectWorkflow('')}>
            返回此產品的 Workflow Board
          </button>
        </div>
      ) : selectedWorkflow ? (
        <WorkflowDetail
          productId={productId}
          planningWorkflow={selectedWorkflow}
          backlogItems={planning.backlog.items}
          catalogItems={planning.catalog.pbis}
          canPlan={canPlan}
          pendingOp={pendingOp}
          onRunOperation={runOperation}
          onBackToBoard={() => selectWorkflow('')}
          onRefreshPlanning={() => loadPlanning()}
        />
      ) : (
        <div>
          <div style={styles.headerRow}>
            <div>
              <h2 style={{ margin: 0, fontSize: '20px' }}>Workflow 生命週期看板</h2>
              <div style={{ fontSize: '13px', color: '#475569' }}>
                共 {planning.workflows.length} 筆工作流程 · 原生 PBI {planning.backlog.items.length} 筆 · 外部觀察{' '}
                {planning.catalog.pbis.length} 筆
              </div>
            </div>
            {canPlan && (
              <button
                type="button"
                style={locked ? styles.disabledButton : styles.primaryButton}
                disabled={locked}
                onClick={() => setShowCreateForm((v) => !v)}
              >
                {showCreateForm ? '關閉建立工作表單' : '建立新工作 (可無 PBI 或多選 PBI)'}
              </button>
            )}
          </div>

          {canPlan && showCreateForm && (
            <form onSubmit={handleCreateWorkflow} style={styles.card} data-testid="create-workflow-form">
              <h3 style={{ marginTop: 0, fontSize: '16px' }}>建立新工作流程 (expectedRevision: 0)</h3>
              <div style={{ display: 'grid', gap: '8px', marginBottom: '10px' }}>
                <input
                  type="text"
                  value={createTitle}
                  onChange={(e) => setCreateTitle(e.target.value)}
                  placeholder="工作標題"
                  style={styles.input}
                  disabled={locked}
                />
                <input
                  type="text"
                  value={createGoal}
                  onChange={(e) => setCreateGoal(e.target.value)}
                  placeholder="工作目標 (goal)"
                  style={styles.input}
                  disabled={locked}
                />
              </div>

              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(280px, 1fr))', gap: '12px', marginBottom: '12px' }}>
                <div style={styles.subCard}>
                  <div style={{ fontWeight: 600, marginBottom: '6px' }}>
                    選取原生 PBI ({planning.backlog.items.length})
                  </div>
                  {planning.backlog.items.length === 0 ? (
                    <div style={{ fontSize: '12px', color: '#64748b' }}>目前沒有原生 PBI（可建立無 PBI 的工作）。</div>
                  ) : (
                    <div style={{ maxHeight: '200px', overflowY: 'auto' }}>
                      {planning.backlog.items.map((item) => {
                        const id = extractNativeId(item);
                        const key = pbiSelectionKey(item);
                        return (
                          <label key={key} style={{ display: 'flex', alignItems: 'center', gap: '6px', fontSize: '13px', padding: '3px 0' }}>
                            <input
                              type="checkbox"
                              checked={Boolean(selectedPbiKeys[key])}
                              disabled={locked}
                              onChange={(e) => setSelectedPbiKeys((p) => ({ ...p, [key]: e.target.checked }))}
                            />
                            <span>
                              {id} {item.title || ''} (v:{extractNativeVersion(item)})
                            </span>
                          </label>
                        );
                      })}
                    </div>
                  )}
                </div>

                <div style={styles.subCard}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '6px' }}>
                    <strong>外部觀察 PBI ({planning.catalog.pbis.length})</strong>
                    <select
                      aria-label="建立工作時的外部項目分組"
                      value={extGroupBy}
                      onChange={(e) => setExtGroupBy(e.target.value)}
                      style={{ fontSize: '12px', padding: '2px 6px' }}
                    >
                      <option value="auto">自動分組</option>
                      <option value="project_status">依 Project 狀態</option>
                      <option value="state">依 Issue 開關狀態</option>
                    </select>
                  </div>
                  <div style={{ fontSize: '12px', color: '#475569', marginBottom: '6px' }}>
                    修訂：{planning.catalog.revision} · 涵蓋：{coverageLabel(planning.catalog.coverage)} · 觀察時間：
                    {planning.catalog.observed_at ? formatDateTime(planning.catalog.observed_at) : '空'}
                  </div>
                  {planning.catalog.pbis.length === 0 ? (
                    <div style={{ fontSize: '12px', color: '#64748b' }} data-testid="catalog-empty-state">
                      {planning.catalog.coverage === 'complete'
                        ? '已確認零筆外部項目（complete 且清單為空）。'
                        : planning.catalog.coverage === 'partial'
                          ? '目前僅部分觀察且清單為空，尚未確認為零筆。'
                          : planning.catalog.coverage === 'stale'
                            ? '沿用過期觀察且清單為空，請注意資料時效。'
                            : '尚未載入外部觀察（修訂 0 / unknown）。'}
                    </div>
                  ) : (
                    <div style={{ maxHeight: '200px', overflowY: 'auto' }}>
                      {groupedCatalog.groups.map(([groupName, groupItems]) => (
                        <div key={groupName} style={{ marginBottom: '6px' }}>
                          <div style={{ fontSize: '12px', fontWeight: 600, color: '#334155' }}>{groupName}</div>
                          {groupItems.map((item) => {
                            const key = pbiSelectionKey(item);
                            return (
                              <label key={key} style={{ display: 'flex', alignItems: 'flex-start', gap: '6px', fontSize: '12px', padding: '3px 0' }}>
                                <input
                                  type="checkbox"
                                  checked={Boolean(selectedPbiKeys[key])}
                                  disabled={locked}
                                  onChange={(e) => setSelectedPbiKeys((p) => ({ ...p, [key]: e.target.checked }))}
                                />
                                <span>
                                  <strong>{item.repository_id}</strong> #{item.issue_number ?? item.number ?? item.issue_id}{' '}
                                  {item.title} · 狀態：{item.issue_state}
                                  {item.project_status ? ` · Project：${item.project_status}` : ''} · v:{item.source_version} ·{' '}
                                  {formatDateTime(item.observed_at)}
                                </span>
                              </label>
                            );
                          })}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>

              <button type="submit" style={locked ? styles.disabledButton : styles.primaryButton} disabled={locked}>
                送出建立工作（已選 {Object.values(selectedPbiKeys).filter(Boolean).length} 筆 PBI）
              </button>
            </form>
          )}

          <div style={{ overflowX: 'auto', paddingBottom: '8px' }} data-testid="workflow-board-columns">
            <div style={{ display: 'grid', gridTemplateColumns: `repeat(${groupedWorkflows.length}, minmax(250px, 1fr))`, gap: '12px', minWidth: `${groupedWorkflows.length * 250}px` }}>
              {groupedWorkflows.map((col) => (
                <div key={col.key} style={styles.card} data-testid={`wf-col-${col.key}`}>
                  <div style={{ fontWeight: 600, marginBottom: '10px', fontSize: '14px' }}>
                    {col.label} ({col.workflows.length})
                  </div>
                  {col.workflows.length === 0 ? (
                    <div style={{ fontSize: '12px', color: '#94a3b8' }}>尚無此狀態工作</div>
                  ) : (
                    col.workflows.map((wf) => {
                      const wfId = wf.workflow_ref?.workflow_id ?? wf.workflow_id;
                      return (
                        <div key={workflowRefKey(wf, productId)} style={styles.subCard}>
                          <div style={{ fontWeight: 600, fontSize: '14px' }}>{wf.title || wfId}</div>
                          <div style={{ fontSize: '12px', color: '#475569', margin: '4px 0' }}>
                            <span style={styles.badge}>{statusLabel(wf.status)}</span>
                            <span style={{ ...styles.mono, marginLeft: '6px' }}>rev {wf.revision}</span>
                          </div>
                          <div style={{ fontSize: '12px', color: '#475569', marginBottom: '8px' }}>
                            關聯 PBI：{wf.pbis.length} · 受阻：{wf.blocked_tasks} · 待決：{wf.pending_decisions}
                            <div>更新：{formatDateTime(wf.updated_at)}</div>
                          </div>
                          <button type="button" style={styles.primaryButton} onClick={() => selectWorkflow(wfId)}>
                            開啟詳情
                          </button>
                        </div>
                      );
                    })
                  )}
                </div>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

export { ProductOverview, PbiWorkflows };
