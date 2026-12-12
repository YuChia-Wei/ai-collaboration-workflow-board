import React, { useState, useEffect, useRef } from 'react';
import { fetchJsonSafe, triggerFileDownload, utf8ByteLength } from './recordCommands.js';
import { S } from './recordStyles.js';

export function PortableTransfer({ activeNamespace, canPlan, buildUrl, buildHeaders, refresh, close }) {
  const lifetime = useRef(null);
  useEffect(() => {
    const controller = new AbortController();
    lifetime.current = controller;
    return () => controller.abort();
  }, []);
  const [portabilityStatus, setPortabilityStatus] = useState({ loading: false, error: '', info: '' });
  const [importText, setImportText] = useState('');
  const [preflightResult, setPreflightResult] = useState(null);
  const restoreNamespace = activeNamespace;
  const [restoreConfirmed, setRestoreConfirmed] = useState(false);

  const handleExportDownload = async () => {
    setPortabilityStatus({ loading: true, error: '', info: '' });
    const res = await fetchJsonSafe(buildUrl('/export'), {
      method: 'GET',
      headers: buildHeaders(false),
      credentials: 'omit',
      signal: lifetime.current.signal,
    });
    if (lifetime.current.signal.aborted) return;
    if (!res.ok) {
      setPortabilityStatus({ loading: false, error: `匯出失敗：${res.errorText}`, info: '' });
      return;
    }
    // The digest covers the numeric tokens in the payload, including large integers.
    // Keep the response text intact all the way to the destination.
    const content = res.rawText;
    const stamp = new Date().toISOString().replace(/[:.]/g, '-');
    const nsPart = activeNamespace || 'default';
    triggerFileDownload(`workflow-portable-local-${nsPart}-${stamp}.json`, content, 'application/json;charset=utf-8');
    setPortabilityStatus({
      loading: false,
      error: '',
      info: `已完成匯出下載（不包含任何授權 token，大小 ${utf8ByteLength(content)} bytes）。`,
    });
  };

  const handleImportFileChange = async (event) => {
    const file = event.target.files?.[0];
    if (!file) return;
    setPreflightResult(null);
    setRestoreConfirmed(false);
    setImportText('');
    setPortabilityStatus({ loading: true, error: '', info: '' });
    try {
      setImportText(await file.text());
      setPortabilityStatus({ loading: false, error: '', info: '' });
    } catch {
      setPortabilityStatus({ loading: false, error: '無法讀取套件檔案。', info: '' });
    }
  };

  const handlePreflight = async () => {
    try {
      const value = JSON.parse(importText);
      if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error('套件必須為物件');
    } catch (err) {
      setPortabilityStatus({ loading: false, error: `匯入套件 JSON 格式錯誤：${err.message}`, info: '' });
      return;
    }
    setPortabilityStatus({ loading: true, error: '', info: '' });
    setPreflightResult(null);
    setRestoreConfirmed(false);

    const res = await fetchJsonSafe(buildUrl('/preflight'), {
      method: 'POST',
      headers: buildHeaders(true),
      credentials: 'omit',
      signal: lifetime.current.signal,
      body: importText,
    });

    if (lifetime.current.signal.aborted) return;
    if (!res.ok) {
      setPortabilityStatus({ loading: false, error: `Preflight 檢查失敗：${res.errorText}`, info: '' });
      setPreflightResult({ ok: false, data: res.data, error: res.errorText });
      return;
    }
    setPreflightResult({ ok: true, data: res.data, packageText: importText });
    setPortabilityStatus({
      loading: false,
      error: '',
      info: 'Preflight 檢查完成（未寫入目標）。請核對內容並勾選確認後再執行還原。',
    });
  };

  const handleRestore = async () => {
    if (!canPlan || !preflightResult?.ok || !restoreConfirmed || preflightResult.packageText !== importText) return;
    setPortabilityStatus({ loading: true, error: '', info: '' });
    const body = '{"namespace":' + JSON.stringify(activeNamespace) + ',"package":' + preflightResult.packageText + '}';
    const res = await fetchJsonSafe(buildUrl('/restore'), {
      method: 'POST',
      headers: buildHeaders(true),
      credentials: 'omit',
      signal: lifetime.current.signal,
      body,
    });
    if (lifetime.current.signal.aborted) return;
    if (!res.ok) {
      setPortabilityStatus({ loading: false, error: `還原失敗：${res.errorText}`, info: '' });
      return;
    }
    setPortabilityStatus({
      loading: false,
      error: '',
      info: '還原完成！已刷新工作紀錄列表。',
    });
    setRestoreConfirmed(false);
    setPreflightResult(null);
    refresh();
  };

  return (
    <div style={{ ...S.card, marginBottom: '12px' }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '8px' }}>
        <h3 style={{ margin: 0, fontSize: '15px' }}>可攜套件匯出與還原（Export / Preflight / Restore）</h3>
        <button type="button" style={S.btn} onClick={close}>
          關閉
        </button>
      </div>

      {portabilityStatus.error ? (
        <div role="alert" style={{ ...S.alertErr, marginBottom: '8px' }}>
          {portabilityStatus.error}
        </div>
      ) : null}
      {portabilityStatus.info ? (
        <div role="status" aria-live="polite" style={{ ...S.alertOk, marginBottom: '8px' }}>
          {portabilityStatus.info}
        </div>
      ) : null}

      <div style={{ ...S.subCard, marginBottom: '10px' }}>
        <div style={{ fontWeight: 600, fontSize: '13px', marginBottom: '6px' }}>
          1. 匯出目前範圍的可攜套件（GET /export）
        </div>
        <div style={S.row}>
          <button
            type="button"
            style={S.btnPrimary}
            disabled={portabilityStatus.loading}
            onClick={handleExportDownload}
          >
            {portabilityStatus.loading ? '處理中…' : '下載 workflow-portable JSON'}
          </button>
          <span style={S.muted}>
            匯出為一致性快照，不含任何授權 token；歷史作者與角色僅供稽核描述。
          </span>
        </div>
      </div>

      <div style={S.subCard}>
        <div style={{ fontWeight: 600, fontSize: '13px', marginBottom: '6px' }}>
          2. 匯入套件：先執行 Preflight（不寫入），核對後再確認還原
        </div>
        <div style={S.col}>
          <div style={S.row}>
            <label style={S.label} htmlFor="wr-import-file">
              選擇套件 JSON 檔案
              <input
                id="wr-import-file"
                disabled={portabilityStatus.loading}
                type="file"
                accept="application/json,.json"
                onChange={handleImportFileChange}
              />
            </label>
            <label style={S.label} htmlFor="wr-restore-ns">
              還原目標 Namespace（依目前授權範圍）
              <input
                id="wr-restore-ns"
                style={S.input}
                value={restoreNamespace}
                readOnly
              />
            </label>
          </div>
          <label style={S.label} htmlFor="wr-import-json">
            套件 JSON 內容
            <textarea
              id="wr-import-json"
              disabled={portabilityStatus.loading}
              rows={5}
              style={S.textarea}
              value={importText}
              onChange={(e) => {
                setImportText(e.target.value);
                setPortabilityStatus({ loading: false, error: '', info: '' });
                setPreflightResult(null);
                setRestoreConfirmed(false);
              }}
              placeholder="貼上或上傳 workflow-portable JSON"
            />
          </label>

          <div style={S.row}>
            <button
              type="button"
              style={S.btn}
              disabled={portabilityStatus.loading || !importText.trim()}
              onClick={handlePreflight}
            >
              執行 Preflight 檢查（POST /preflight）
            </button>
          </div>

          {preflightResult ? (
            <div style={preflightResult.ok ? S.alertInfo : S.alertErr}>
              <div style={{ fontWeight: 700, marginBottom: '4px' }}>
                Preflight 結果：{preflightResult.ok ? '通過檢查' : '檢查未通過'}
              </div>
              <pre style={S.pre}>{JSON.stringify(preflightResult.data || preflightResult.error, null, 2)}</pre>
            </div>
          ) : null}

          {preflightResult?.ok ? (
            <div style={S.col}>
              <label style={{ display: 'flex', alignItems: 'center', gap: '8px', fontSize: '13px' }}>
                <input
                  type="checkbox"
                  checked={restoreConfirmed}
                  onChange={(e) => setRestoreConfirmed(e.target.checked)}
                />
                我已核對 Preflight 報告，確認目標 namespace 為「{restoreNamespace || '預設'}」，且了解還原需使用既有授權而非套件內歷史角色。
              </label>
              <div>
                <button
                  type="button"
                  style={{
                    ...S.btnDanger,
                    ...(!restoreConfirmed || !canPlan || portabilityStatus.loading ? S.btnDisabled : {}),
                  }}
                  disabled={!restoreConfirmed || !canPlan || portabilityStatus.loading}
                  onClick={handleRestore}
                >
                  確認執行還原（POST /restore）
                </button>
              </div>
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}
