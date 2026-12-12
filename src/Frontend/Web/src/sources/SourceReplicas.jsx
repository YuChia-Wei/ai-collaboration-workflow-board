import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { DEFAULT_LIMITS, mergeLimits } from './sourceReplicaProtocol.js';
import { getOperationStatus, postQuery } from './sourceReplicaClient.js';
import SourceReplicaBrowser from './SourceReplicaBrowser.jsx';
import SourceReplicaUploader from './SourceReplicaUploader.jsx';

const shellStyle = {
  display: 'flex',
  flexDirection: 'column',
  gap: '14px',
  fontFamily: 'system-ui, -apple-system, "Segoe UI", Roboto, "Noto Sans TC", sans-serif',
  color: '#0f172a'
};

const panelStyle = {
  border: '1px solid #cbd5e1',
  borderRadius: '8px',
  background: '#ffffff',
  padding: '14px'
};

const tabBtnStyle = (active) => ({
  padding: '8px 14px',
  borderRadius: '6px',
  border: active ? '1px solid #0f766e' : '1px solid #cbd5e1',
  background: active ? '#0f766e' : '#f8fafc',
  color: active ? '#ffffff' : '#0f172a',
  fontWeight: 600,
  fontSize: '13px',
  cursor: 'pointer'
});

export function SourceReplicas({ product, canPlan = false }) {
  const projectId = product?.id || '';

  const [activeView, setActiveView] = useState('browse'); // 'browse' | 'upload' | 'operation'
  const [capabilities, setCapabilities] = useState(null);
  const [capLoading, setCapLoading] = useState(false);
  const [capError, setCapError] = useState('');

  const [selectedTarget, setSelectedTarget] = useState(null);
  const [prefillTarget, setPrefillTarget] = useState(null);
  const [refreshToken, setRefreshToken] = useState(0);

  // Operation lookup state (replica.operation.get)
  const [lookupOpId, setLookupOpId] = useState('');
  const [lookupLoading, setLookupLoading] = useState(false);
  const [lookupError, setLookupError] = useState('');
  const [lookupResult, setLookupResult] = useState(null);

  const limits = useMemo(() => {
    return mergeLimits(capabilities?.limits || DEFAULT_LIMITS);
  }, [capabilities]);

  const loadCapabilities = useCallback(async () => {
    if (!projectId) return;
    setCapLoading(true);
    setCapError('');
    try {
      const res = await postQuery({
        projectId,
        query: 'replica.capabilities',
        payload: {}
      });
      setCapabilities(res);
    } catch (err) {
      setCapError(err.message || '讀取 replica.capabilities 失敗');
    } finally {
      setCapLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    setSelectedTarget(null);
    setPrefillTarget(null);
    setCapabilities(null);
    setLookupResult(null);
    setLookupError('');
    if (projectId) {
      loadCapabilities();
    }
  }, [projectId, loadCapabilities]);

  const handleActivated = ({ sourceId, workflowId, sourceRevision }) => {
    setSelectedTarget({ sourceId, workflowId, sourceRevision });
    setRefreshToken((n) => n + 1);
    setActiveView('browse');
  };

  const handlePrefillUpload = (prefill) => {
    setPrefillTarget(prefill);
    setActiveView('upload');
  };

  const handleOperationLookup = async (e) => {
    e.preventDefault();
    const clean = lookupOpId.trim();
    if (!clean || !projectId) return;
    setLookupLoading(true);
    setLookupError('');
    setLookupResult(null);
    try {
      const res = await getOperationStatus({ projectId, operationId: clean });
      setLookupResult(res);
    } catch (err) {
      setLookupError(err.message || '查詢 operation.get 失敗');
    } finally {
      setLookupLoading(false);
    }
  };

  if (!projectId) {
    return (
      <div style={panelStyle}>
        <strong style={{ fontSize: '15px' }}>來源副本 (SourceReplica)</strong>
        <div style={{ fontSize: '13px', color: '#475569', marginTop: '6px' }}>
          尚未選取產品（缺少 product.id），請先選擇一個已註冊產品。
        </div>
      </div>
    );
  }

  return (
    <div style={shellStyle}>
      {/* Header & capability bounds */}
      <div style={panelStyle}>
        <div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: '10px', alignItems: 'center' }}>
          <div>
            <div style={{ fontSize: '17px', fontWeight: 700 }}>
              本地來源副本瀏覽與匯入 — {product.name || product.title || projectId}
            </div>
            <div style={{ fontSize: '12px', color: '#475569', marginTop: '4px' }}>
              store: <code>local</code> · namespace: <code>personal</code> · project_id: <code>{projectId}</code> · 權限：{' '}
              <strong>{canPlan ? '可讀寫 (read + plan)' : '唯讀 (read only)'}</strong>
            </div>
          </div>
          <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
            <button type="button" style={tabBtnStyle(activeView === 'browse')} onClick={() => setActiveView('browse')}>
              修訂瀏覽與任務看板
            </button>
            <button type="button" style={tabBtnStyle(activeView === 'upload')} onClick={() => setActiveView('upload')}>
              本地 Manifest 與檔案匯入
            </button>
            <button type="button" style={tabBtnStyle(activeView === 'operation')} onClick={() => setActiveView('operation')}>
              操作狀態查詢 (operation.get)
            </button>
          </div>
        </div>

        {capLoading && <div style={{ fontSize: '12px', color: '#475569', marginTop: '8px' }}>正在查詢服務能力與上限...</div>}
        {capError && (
          <div style={{ marginTop: '8px', padding: '8px', background: '#fffbeb', border: '1px solid #fcd34d', borderRadius: '6px', fontSize: '12px', color: '#92400e' }}>
            無法取得伺服器能力宣告（已套用規格預設上限）：{capError}
          </div>
        )}
        <div style={{ fontSize: '11px', color: '#64748b', marginTop: '8px', display: 'flex', flexWrap: 'wrap', gap: '12px' }}>
          <span>單次請求上限: {limits.maxRequestBytes} B</span>
          <span>Manifest 上限: {limits.maxManifestBytes} B</span>
          <span>區塊大小: {limits.chunkSize} B</span>
          <span>單批區塊數: {limits.maxChunkBatch}</span>
          <span>單檔上限: {limits.maxFileBytes} B</span>
          <span>版本總上限: {limits.maxVersionBytes} B</span>
          <span>檔案數上限: {limits.maxFiles}</span>
        </div>
      </div>

      {activeView === 'browse' && (
        <SourceReplicaBrowser key={JSON.stringify([projectId, selectedTarget])}
          product={product}
          limits={limits}
          selectedTarget={selectedTarget}
          onSelectTarget={setSelectedTarget}
          refreshToken={refreshToken}
          onPrefillUpload={canPlan ? handlePrefillUpload : null}
        />
      )}

      {activeView === 'upload' && (
        <SourceReplicaUploader
          product={product}
          canPlan={canPlan}
          limits={limits}
          prefillTarget={prefillTarget}
          onActivated={handleActivated}
        />
      )}

      {activeView === 'operation' && (
        <div style={panelStyle}>
          <strong style={{ fontSize: '14px', display: 'block', marginBottom: '8px' }}>
            查詢操作收據 (replica.operation.get)
          </strong>
          <form onSubmit={handleOperationLookup} style={{ display: 'flex', gap: '8px', flexWrap: 'wrap', marginBottom: '10px' }}>
            <input
              style={{ padding: '7px 10px', borderRadius: '6px', border: '1px solid #cbd5e1', fontSize: '13px', flex: '1 1 260px' }}
              value={lookupOpId}
              onChange={(e) => setLookupOpId(e.target.value)}
              placeholder="輸入 operation_id"
            />
            <button
              type="submit"
              style={tabBtnStyle(true)}
              disabled={lookupLoading || !lookupOpId.trim()}
            >
              {lookupLoading ? '查詢中...' : '查詢狀態'}
            </button>
            {lookupResult && (
              <button
                type="button"
                style={tabBtnStyle(false)}
                onClick={() => {
                  setLookupResult(null);
                  setLookupError('');
                }}
              >
                清除結果
              </button>
            )}
          </form>
          {lookupError && (
            <div style={{ padding: '8px', background: '#fef2f2', color: '#991b1b', borderRadius: '6px', fontSize: '12px' }}>
              {lookupError}
            </div>
          )}
          {lookupResult && (
            <div style={{ padding: '10px', background: '#f8fafc', borderRadius: '6px', border: '1px solid #e2e8f0', fontSize: '12px' }}>
              <div>
                <strong>operation_id:</strong> <code>{lookupResult.operation_id}</code> · <strong>status:</strong>{' '}
                <code>{lookupResult.status}</code>
              </div>
              <pre style={{ margin: '8px 0 0', background: '#ffffff', padding: '8px', borderRadius: '4px', overflow: 'auto' }}>
                {JSON.stringify(lookupResult.receipt ?? lookupResult.raw, null, 2)}
              </pre>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

export default SourceReplicas;
