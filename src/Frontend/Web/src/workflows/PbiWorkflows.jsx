import React, { useEffect, useState, useCallback, useMemo } from 'react';
import {
  styles,
  getProductId,
  fetchProductPlanning,
  pbiMatchesItem,
  isExternalPbi,
  extractNativeId,
  extractNativeVersion,
  toPbiSelectionPayload,
  createPlanningOperationRequest,
  sendPreparedOperation,
  generateOperationId,
  statusLabel,
  formatDateTime,
  writeUrlState,
  workflowRefKey
} from './api';

export function PbiWorkflows({ product, item, canPlan = false, onOpenWorkflow }) {
  const productId = getProductId(product);
  const [planning, setPlanning] = useState(null);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState('');
  const [pendingOp, setPendingOp] = useState(null);
  const [opFeedback, setOpFeedback] = useState(null);
  const [quickTitle, setQuickTitle] = useState('');
  const [quickGoal, setQuickGoal] = useState('');
  const [showQuickCreate, setShowQuickCreate] = useState(false);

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
    setPendingOp({ ...preparedOp, status: 'in_flight', message: '送出操作中...' });
    setOpFeedback(null);
    const result = await sendPreparedOperation(preparedOp);
    if (result.outcome === 'accepted') {
      setPendingOp(null);
      setOpFeedback({ kind: 'success', text: successMessage, receipt: result.receipt });
      setShowQuickCreate(false);
      setQuickTitle('');
      setQuickGoal('');
      await loadPlanning();
      return true;
    }
    if (result.outcome === 'rejected') {
      setPendingOp(null);
      setOpFeedback({
        kind: 'error',
        text: `${result.message} [${result.errorCode}] 請重新讀取後再送出新操作。`,
        receipt: result.receipt
      });
      return false;
    }
    setPendingOp({
      ...preparedOp,
      status: 'ambiguous',
      message: result.message,
      errorCode: result.errorCode
    });
    return false;
  };

  const handleQuickCreate = async (e) => {
    e.preventDefault();
    if (!canPlan || pendingOp || !item) return;
    const sourceTarget = analysis.currentSourceItem || item;
    const wfId = generateOperationId('WF');
    const opId = generateOperationId('OP');
    const selection = toPbiSelectionPayload(sourceTarget, analysis.isExternal);
    const prepared = createPlanningOperationRequest({
      productId,
      workflowId: wfId,
      operationId: opId,
      body: {
        type: 'workflow.create',
        expectedRevision: 0,
        title: quickTitle.trim() || `處理 ${sourceTarget.title || extractNativeId(sourceTarget) || `#${sourceTarget.issue_id}`}`,
        goal: quickGoal.trim() || '針對選取工作項目建立協作流程',
        pbis: [selection]
      }
    });
    await runOp(prepared, `已建立工作流程 ${wfId} 並關聯此項目。`);
  };

  const openWorkflow = (wfId) => {
    if (writeUrlState({ board: 'workflows', workflowId: wfId, productId, replace: false }) && typeof onOpenWorkflow === 'function') {
      onOpenWorkflow(wfId);
    }
  };

  if (!item) {
    return <div style={styles.card}>未指定工作項目。</div>;
  }

  if (loading && !planning) {
    return <div style={styles.card}>載入項目關聯工作流程中...</div>;
  }

  if (loadError) {
    return (
      <div style={styles.errorBanner}>
        讀取產品規劃失敗：{loadError}
        <button type="button" style={{ ...styles.button, marginLeft: '10px' }} onClick={() => loadPlanning()}>
          重試讀取
        </button>
      </div>
    );
  }

  const notFoundInProduct =
    planning && !analysis.inCurrentSource && analysis.historyMatches.length === 0;

  if (notFoundInProduct) {
    return (
      <div style={styles.warnBanner} data-testid="pbi-not-found-in-product">
        此產品查無該項目。
      </div>
    );
  }

  const displayItem = analysis.currentSourceItem || item;
  const locked = Boolean(pendingOp);

  return (
    <div style={styles.card} data-testid="pbi-workflows">
      <div style={styles.headerRow}>
        <div>
          <h4 style={{ margin: 0, fontSize: '15px' }}>
            關聯工作流程（目前連結：{analysis.linkedWorkflows.length}）
          </h4>
          <div style={{ fontSize: '12px', color: '#475569', marginTop: '4px' }}>
            {analysis.isExternal ? (
              <>
                外部項目：{displayItem.repository_id} #{displayItem.issue_number ?? displayItem.number ?? displayItem.issue_id}{' '}
                （Issue ID: {displayItem.issue_id}） · 狀態：{displayItem.issue_state}{' '}
                {displayItem.project_status ? `· Project 狀態：${displayItem.project_status}` : ''}{' '}
                · 來源版本：{displayItem.source_version ?? displayItem.version ?? '無'}{' '}
                · 觀察時間：{formatDateTime(displayItem.observed_at)}
              </>
            ) : (
              <>
                原生項目：{extractNativeId(displayItem)} · 目前版本：{extractNativeVersion(displayItem) || '無'}
              </>
            )}
          </div>
        </div>
        <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
          <button type="button" style={styles.button} onClick={() => loadPlanning()} disabled={locked}>
            重新整理
          </button>
          {canPlan && analysis.inCurrentSource && (
            <button
              type="button"
              style={locked ? styles.disabledButton : styles.primaryButton}
              disabled={locked}
              onClick={() => setShowQuickCreate((v) => !v)}
            >
              {showQuickCreate ? '收起建立表單' : '從此項目建立工作'}
            </button>
          )}
        </div>
      </div>

      {pendingOp && (
        <div style={styles.warnBanner} data-testid="pbi-pending-op">
          <div style={{ fontWeight: 600 }}>操作處理中／未確認回條，暫停其他寫入操作</div>
          <div style={{ fontSize: '13px', marginTop: '4px' }}>
            Operation ID：<span style={styles.mono}>{pendingOp.operationId}</span> — {pendingOp.message}
          </div>
          {pendingOp.status === 'ambiguous' && (
            <button
              type="button"
              style={{ ...styles.primaryButton, marginTop: '8px' }}
              onClick={() => runOp(pendingOp, '重送操作已確認成功。')}
            >
              重送相同請求
            </button>
          )}
        </div>
      )}

      {opFeedback && (
        <div style={opFeedback.kind === 'error' ? styles.errorBanner : styles.successBanner}>
          {opFeedback.text}
          {opFeedback.receipt && <p>操作 {opFeedback.receipt.operation_id} · 產品 {opFeedback.receipt.workflow_ref.project_id}
            {' · 工作 '}{opFeedback.receipt.workflow_ref.workflow_id} · 修訂 {opFeedback.receipt.revision ?? opFeedback.receipt.current_revision ?? '未知'}</p>}
        </div>
      )}

      {!analysis.inCurrentSource && analysis.historyMatches.length > 0 && (
        <div style={styles.warnBanner} data-testid="pbi-removed-from-source">
          本次來源{analysis.isExternal ? `觀察（${planning.catalog.coverage}）` : '待辦'}中沒有此項目。以下是選取時保存的版本與關聯歷史。
        </div>
      )}

      {canPlan && showQuickCreate && (
        <form onSubmit={handleQuickCreate} style={styles.subCard}>
          <div style={{ fontWeight: 600, marginBottom: '6px' }}>建立並關聯新工作流程</div>
          <div style={{ display: 'grid', gap: '8px', marginBottom: '8px' }}>
            <input
              type="text"
              value={quickTitle}
              onChange={(e) => setQuickTitle(e.target.value)}
              placeholder="工作標題（選填）"
              style={styles.input}
              disabled={locked}
            />
            <input
              type="text"
              value={quickGoal}
              onChange={(e) => setQuickGoal(e.target.value)}
              placeholder="工作目標（選填）"
              style={styles.input}
              disabled={locked}
            />
          </div>
          <button type="submit" style={locked ? styles.disabledButton : styles.primaryButton} disabled={locked}>
            送出建立並關聯
          </button>
        </form>
      )}

      {analysis.linkedWorkflows.length === 0 ? (
        <div style={{ fontSize: '13px', color: '#64748b' }}>目前沒有正在連結此項目的工作流程。</div>
      ) : (
        <div>
          {analysis.linkedWorkflows.map(({ workflow, savedLink }) => {
            const wfId = workflow.workflow_ref?.workflow_id ?? workflow.workflow_id;
            return (
              <div
                key={workflowRefKey(workflow, productId)}
                style={{ ...styles.subCard, display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '8px' }}
              >
                <div>
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flexWrap: 'wrap' }}>
                    <strong>{workflow.title || wfId}</strong>
                    <span style={styles.badge}>{statusLabel(workflow.status)}</span>
                    <span style={{ ...styles.mono, color: '#64748b' }}>rev {workflow.revision}</span>
                  </div>
                  <div style={{ fontSize: '12px', color: '#475569', marginTop: '4px' }}>
                    儲存來源版本：{savedLink.source_version ?? '未知'}
                    {savedLink.title ? ` · 快照標題：${savedLink.title}` : ''}
                    {` · 更新：${formatDateTime(workflow.updated_at)}`}
                  </div>
                </div>
                <button type="button" style={styles.button} onClick={() => openWorkflow(wfId)}>
                  開啟工作詳情
                </button>
              </div>
            );
          })}
        </div>
      )}

      {analysis.historyMatches.some((m) => !m.savedLink) && (
        <div style={{ marginTop: '10px' }}>
          <div style={{ fontSize: '13px', fontWeight: 600, marginBottom: '6px' }}>歷史關聯紀錄（已解除）</div>
          {analysis.historyMatches
            .filter((m) => !m.savedLink)
            .map(({ workflow, historyEntries }) => {
              const wfId = workflow.workflow_ref?.workflow_id ?? workflow.workflow_id;
              const latest = historyEntries.at(-1)?.pbis.find(p=>pbiMatchesItem(p,item));
              return (
                <div key={workflowRefKey(workflow, productId)} style={styles.subCard}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: '8px' }}>
                    <span>
                      <strong>{workflow.title || wfId}</strong>（歷史儲存版本：
                      {latest?.source_version ?? '未知'}）
                    </span>
                    <button type="button" style={styles.button} onClick={() => openWorkflow(wfId)}>
                      開啟工作詳情
                    </button>
                  </div>
                </div>
              );
            })}
        </div>
      )}
    </div>
  );
}
