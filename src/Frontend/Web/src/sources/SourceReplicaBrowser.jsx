import { VerifiedDocument, fileGroup } from './VerifiedDocument.jsx';
import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  DEFAULT_LIMITS,
  decodeUtf8Strict,
  formatByteSize,
  validateAsciiId
} from './sourceReplicaProtocol.js';
import {
  assertSameReplicaRef,
  fetchAndVerifyFile,
  postQuery,
  verifyReconstructedManifest
} from './sourceReplicaClient.js';

const cardBoxStyle = {
  border: '1px solid #cbd5e1',
  borderRadius: '8px',
  background: '#ffffff',
  padding: '14px'
};

const btnStyle = {
  padding: '6px 12px',
  borderRadius: '6px',
  border: '1px solid #94a3b8',
  background: '#f8fafc',
  color: '#0f172a',
  cursor: 'pointer',
  fontSize: '13px',
  fontWeight: 600
};

const primaryBtnStyle = {
  ...btnStyle,
  background: '#0f766e',
  borderColor: '#0f766e',
  color: '#ffffff'
};

const inputStyle = {
  padding: '6px 10px',
  borderRadius: '6px',
  border: '1px solid #cbd5e1',
  fontSize: '13px',
  width: '100%',
  boxSizing: 'border-box'
};

function badgeStyle(bg, color, border) {
  return {
    display: 'inline-block',
    padding: '2px 8px',
    borderRadius: '999px',
    fontSize: '12px',
    fontWeight: 600,
    background: bg,
    color,
    border: `1px solid ${border}`
  };
}

function triggerBrowserDownload(bytes, relativePath) {
  const filename = relativePath.split('/').pop() || 'replica-file.bin';
  const blob = new Blob([bytes], { type: 'application/octet-stream' });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = filename;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function normalizeWorkflowSummary(item) {
  const sourceId = item.source_id || item.source?.id || '';
  const workflowId = item.workflow_id || item.workflow?.id || '';
  const sourceRevision = item.source_revision || '';
  const title = item.title || item.workflow?.title || workflowId || '(未命名 workflow)';
  const status = item.status ?? item.workflow?.status ?? '(無狀態)';
  const boardRevision = item.revision ?? item.board_revision ?? item.head_revision ?? null;
  const manifestHash = item.manifest_hash || '';
  const revisions = Array.isArray(item.revisions) ? item.revisions : null;
  return {
    raw: item,
    sourceId,
    workflowId,
    sourceRevision,
    title,
    status,
    boardRevision,
    manifestHash,
    revisions
  };
}

export default function SourceReplicaBrowser({
  product,
  limits = DEFAULT_LIMITS,
  selectedTarget,
  onSelectTarget,
  refreshToken,
  onPrefillUpload
}) {
  const projectId = product?.id || '';

  // 1) Published workflow list state (replica.list)
  const [listItems, setListItems] = useState([]);
  const [listCursor, setListCursor] = useState(null);
  const [listNextCursor, setListNextCursor] = useState(null);
  const [listHasMore, setListHasMore] = useState(false);
  const [listLoading, setListLoading] = useState(false);
  const [listError, setListError] = useState('');

  // 2) Explicit immutable revision input
  const [formSourceId, setFormSourceId] = useState(selectedTarget?.sourceId || '');
  const [formWorkflowId, setFormWorkflowId] = useState(selectedTarget?.workflowId || '');
  const [formRevision, setFormRevision] = useState(selectedTarget?.sourceRevision || '');
  const [formValidationError, setFormValidationError] = useState('');

  // 3) Bound fixed-version data
  const [activeTab, setActiveTab] = useState('board'); // 'board' | 'manifest'
  const [readLoading, setReadLoading] = useState(false);
  const [readError, setReadError] = useState('');
  const [readResult, setReadResult] = useState(null);

  // 4) Board task cards & diagnostics (replica.board)
  const [boardLoading, setBoardLoading] = useState(false);
  const [boardError, setBoardError] = useState('');
  const [boardOffset, setBoardOffset] = useState(0);
  const [boardOffsetHistory, setBoardOffsetHistory] = useState([]);
  const [boardPageLimit, setBoardPageLimit] = useState(Math.min(20, limits.maxBoardPage || 50));
  const [boardData, setBoardData] = useState(null);
  const [cardSearch, setCardSearch] = useState('');
  const [cardStatusFilter, setCardStatusFilter] = useState('__ALL__');
  const [cardPathFilter, setCardPathFilter] = useState('');

  // 5) Manifest files & full manifest hash verification (replica.manifest)
  const [manifestLoading, setManifestLoading] = useState(false);
  const [manifestError, setManifestError] = useState('');
  const [manifestOffset, setManifestOffset] = useState(0);
  const [manifestOffsetHistory, setManifestOffsetHistory] = useState([]);
  const [manifestPage, setManifestPage] = useState(null);
  const [manifestVerifyState, setManifestVerifyState] = useState(null);

  // 6) Verified file download & UTF-8 preview
  const [fileBusyPath, setFileBusyPath] = useState('');
  const [fileProgress, setFileProgress] = useState(null);
  const [fileActionMessage, setFileActionMessage] = useState('');
  const [fileActionError, setFileActionError] = useState('');
  const [previewDoc, setPreviewDoc] = useState(null);
  const fileSelection = useRef(0);
  useEffect(() => () => { fileSelection.current++; }, []);

  const loadWorkflowList = useCallback(
    async (cursorValue = null, append = false) => {
      if (!projectId) return;
      setListLoading(true);
      setListError('');
      try {
        const limit = Math.min(20, limits.maxListPage || 50);
        const res = await postQuery({
          projectId,
          query: 'replica.list',
          payload: { limit, cursor: cursorValue }
        });
        const rawItems = Array.isArray(res.items)
          ? res.items
          : Array.isArray(res.workflows)
          ? res.workflows
          : Array.isArray(res.replicas)
          ? res.replicas
          : Array.isArray(res.summaries)
          ? res.summaries
          : [];
        const normalized = rawItems.map(normalizeWorkflowSummary);
        setListItems((prev) => (append ? [...prev, ...normalized] : normalized));
        setListCursor(cursorValue);
        const next = res.next_cursor ?? res.cursor ?? null;
        setListNextCursor(next);
        setListHasMore(Boolean(res.has_more ?? (next !== null && next !== '')));
      } catch (err) {
        setListError(err.message || '載入已發布 workflow 清單失敗');
      } finally {
        setListLoading(false);
      }
    },
    [projectId, limits.maxListPage]
  );

  useEffect(() => {
    loadWorkflowList(null, false);
  }, [loadWorkflowList, refreshToken]);

  useEffect(() => {
    if (selectedTarget?.sourceId) setFormSourceId(selectedTarget.sourceId);
    if (selectedTarget?.workflowId) setFormWorkflowId(selectedTarget.workflowId);
    if (selectedTarget?.sourceRevision) setFormRevision(selectedTarget.sourceRevision);
  }, [selectedTarget]);

  const fetchBoardPage = useCallback(
    async ({ target, offset, limit, previousMeta }) => {
      setBoardLoading(true);
      setBoardError('');
      try {
        const clampedLimit = Math.max(1, Math.min(limit, limits.maxBoardPage || 50));
        const res = await postQuery({
          projectId,
          query: 'replica.board',
          payload: {
            source_id: target.sourceId,
            workflow_id: target.workflowId,
            source_revision: target.sourceRevision,
            offset,
            limit: clampedLimit
          }
        });
        assertSameReplicaRef(res, target);
        if (res.offset !== undefined && res.offset !== offset) {
          throw new Error(`看板分頁 offset 不符：預期 ${offset}，收到 ${res.offset}`);
        }
        if (previousMeta?.manifest_hash && res.manifest_hash && res.manifest_hash !== previousMeta.manifest_hash) {
          throw new Error('分頁回應的 manifest_hash 與目前鎖定版本不一致，已拒絕對照混用');
        }
        if (
          previousMeta?.projection_version !== undefined &&
          res.projection_version !== undefined &&
          res.projection_version !== previousMeta.projection_version
        ) {
          throw new Error('分頁回應的 projection_version 不一致，已拒絕對照混用');
        }
        const tasks = Array.isArray(res.tasks) ? res.tasks : Array.isArray(res.cards) ? res.cards : [];
        const diagnostics = Array.isArray(res.diagnostics)
          ? res.diagnostics
          : Array.isArray(res.issues)
          ? res.issues
          : [];
        setBoardData({
          ...res,
          tasks,
          diagnostics,
          offset: res.offset ?? offset
        });
        setBoardOffset(res.offset ?? offset);
      } catch (err) {
        setBoardError(err.message || '載入任務看板失敗');
      } finally {
        setBoardLoading(false);
      }
    },
    [projectId, limits.maxBoardPage]
  );

  const fetchManifestPage = useCallback(
    async ({ target, offset, expectedManifestHash }) => {
      setManifestLoading(true);
      setManifestError('');
      try {
        const pageLimit = Math.min(20, limits.maxManifestPage || 50);
        const res = await postQuery({
          projectId,
          query: 'replica.manifest',
          payload: {
            source_id: target.sourceId,
            workflow_id: target.workflowId,
            source_revision: target.sourceRevision,
            offset,
            limit: pageLimit
          }
        });
        assertSameReplicaRef(res, target);
        if (res.offset !== undefined && res.offset !== offset) {
          throw new Error(`Manifest 分頁 offset 不符：預期 ${offset}，收到 ${res.offset}`);
        }
        if (expectedManifestHash && res.manifest_hash && res.manifest_hash !== expectedManifestHash) {
          throw new Error('Manifest 分頁的 manifest_hash 與鎖定版本不一致');
        }
        const files = Array.isArray(res.files) ? res.files : Array.isArray(res.items) ? res.items : [];
        setManifestPage({
          ...res,
          files,
          offset: res.offset ?? offset
        });
        setManifestOffset(res.offset ?? offset);
      } catch (err) {
        setManifestError(err.message || '載入 Manifest 檔案清單失敗');
      } finally {
        setManifestLoading(false);
      }
    },
    [projectId, limits.maxManifestPage]
  );

  // Reset and load immutable revision whenever selectedTarget changes
  useEffect(() => {
    if (!projectId || !selectedTarget?.sourceId || !selectedTarget?.workflowId || !selectedTarget?.sourceRevision) {
      setReadResult(null);
      setBoardData(null);
      setManifestPage(null);
      setManifestVerifyState(null);
      setPreviewDoc(null);
      return;
    }

    let cancelled = false;
    async function loadPinnedRevision() {
      setReadLoading(true);
      setReadError('');
      setReadResult(null);
      setBoardData(null);
      setBoardError('');
      setBoardOffset(0);
      setBoardOffsetHistory([]);
      setManifestPage(null);
      setManifestError('');
      setManifestOffset(0);
      setManifestOffsetHistory([]);
      setManifestVerifyState(null);
      setPreviewDoc(null);
      setFileActionMessage('');
      setFileActionError('');

      try {
        const readRes = await postQuery({
          projectId,
          query: 'replica.read',
          payload: {
            source_id: selectedTarget.sourceId,
            workflow_id: selectedTarget.workflowId,
            source_revision: selectedTarget.sourceRevision
          }
        });
        if (cancelled) return;
        assertSameReplicaRef(readRes, selectedTarget);
        setReadResult(readRes);
        await Promise.all([
          fetchBoardPage({ target: selectedTarget, offset: 0, limit: boardPageLimit, previousMeta: readRes }),
          fetchManifestPage({
            target: selectedTarget,
            offset: 0,
            expectedManifestHash: readRes.manifest_hash
          })
        ]);
      } catch (err) {
        if (!cancelled) {
          setReadError(err.message || '讀取不可變版本中繼資料失敗');
        }
      } finally {
        if (!cancelled) {
          setReadLoading(false);
        }
      }
    }
    loadPinnedRevision();
    return () => {
      cancelled = true;
    };
  }, [projectId, selectedTarget, refreshToken, boardPageLimit, fetchBoardPage, fetchManifestPage]);

  const handleApplyExplicitRevision = (e) => {
    e.preventDefault();
    const sErr = validateAsciiId(formSourceId.trim(), 'source_id');
    const wErr = validateAsciiId(formWorkflowId.trim(), 'workflow_id');
    const rErr = validateAsciiId(formRevision.trim(), 'source_revision');
    const firstErr = sErr || wErr || rErr;
    if (firstErr) {
      setFormValidationError(firstErr);
      return;
    }
    setFormValidationError('');
    onSelectTarget({
      sourceId: formSourceId.trim(),
      workflowId: formWorkflowId.trim(),
      sourceRevision: formRevision.trim()
    });
  };

  async function verifiedManifestFiles() {
      const allFiles = [];
      let offset = 0;
      const pageLimit = Math.min(50, limits.maxManifestPage || 50);
      for (let guard = 0; guard < 200; guard += 1) {
        const res = await postQuery({
          projectId,
          query: 'replica.manifest',
          payload: {
            source_id: selectedTarget.sourceId,
            workflow_id: selectedTarget.workflowId,
            source_revision: selectedTarget.sourceRevision,
            offset,
            limit: pageLimit
          }
        });
        assertSameReplicaRef(res, selectedTarget);
        if (res.offset !== undefined && res.offset !== offset) {
          throw new Error(`Manifest 分頁 offset 不符：預期 ${offset}，收到 ${res.offset}`);
        }
        if (readResult.manifest_hash && res.manifest_hash && res.manifest_hash !== readResult.manifest_hash) {
          throw new Error('驗證過程中偵測到 manifest_hash 不一致');
        }
        const files = Array.isArray(res.files) ? res.files : Array.isArray(res.items) ? res.items : [];
        allFiles.push(...files);
        if (!res.has_more || files.length === 0) {
          break;
        }
        offset += files.length;
      }
      const verification = await verifyReconstructedManifest({
        readResult,
        manifestFiles: allFiles
      });
      if (!verification.verified) throw new Error(verification.reason);
      return allFiles;
  }

  const handleVerifyFullManifest = async () => {
    if (!selectedTarget || !readResult) return;
    setManifestVerifyState({status:'running',message:'正在核對完整檔案清單與雜湊…'});
    try {
      await verifiedManifestFiles();
      setManifestVerifyState({status:'success',message:'重建 Manifest 雜湊與檔案數皆驗證通過'});
    } catch (err) {
      setManifestVerifyState({
        status: 'failed',
        message: `Manifest 雜湊驗證失敗：${err.message}`
      });
    }
  };

  const handleDownloadOrPreviewFile = async (fileOrPath, mode) => {
    if (!selectedTarget) return;
    const targetPath = typeof fileOrPath === 'string' ? fileOrPath : fileOrPath?.path;
    if (!targetPath) return;
    const request = ++fileSelection.current;
    const current = () => request === fileSelection.current;

    setFileBusyPath(targetPath);
    setFileProgress(null);
    setFileActionMessage('');
    setFileActionError('');

    try {
      const files = await verifiedManifestFiles();
      if (!current()) return;
      const fileRecord = files.find(file => file.path === targetPath);
      if (!fileRecord) throw new Error('固定版本清單查無此檔案');
      const verified = await fetchAndVerifyFile({
        projectId,
        sourceId: selectedTarget.sourceId,
        workflowId: selectedTarget.workflowId,
        sourceRevision: selectedTarget.sourceRevision,
        fileRecord,
        manifestHash: readResult.manifest_hash,
        limits,
        onProgress: (p) => { if (current()) setFileProgress(p); }
      });

      if (!current()) return;
      if (mode === 'download') {
        triggerBrowserDownload(verified.bytes, fileRecord.path);
        setFileActionMessage(
          `已驗證並下載 ${fileRecord.path}（${verified.chunkCount} 區塊，${verified.bytes.length} bytes，${verified.sha256}）`
        );
      } else {
        let textContent = null;
        let utf8Warning = '';
        try {
          textContent = decodeUtf8Strict(verified.bytes);
        } catch {
          utf8Warning = '此檔案非有效 UTF-8 文字檔，已完成 SHA-256 驗證；請使用「驗證並下載」取得原始位元組。';
        }
        setPreviewDoc({
          path: fileRecord.path,
          size: verified.bytes.length,
          sha256: verified.sha256,
          chunkCount: verified.chunkCount,
          mode: fileRecord.mode,
          textContent,
          files,
          utf8Warning
        });
        setFileActionMessage(
          `已完成固定版本雜湊驗證：${fileRecord.path}（${verified.chunkCount} 區塊，${verified.sha256}）`
        );
      }
    } catch (err) {
      if (current()) setFileActionError(`檔案 ${targetPath} 驗證或讀取失敗：${err.message}`);
    } finally {
      if (current()) setFileBusyPath('');
    }
  };

  const loadedStatuses = useMemo(() => {
    const set = new Set();
    if (boardData?.tasks) {
      for (const t of boardData.tasks) {
        set.add(t.status === undefined || t.status === null || t.status === '' ? '(未標註狀態)' : String(t.status));
      }
    }
    return Array.from(set);
  }, [boardData]);

  const filteredTasks = useMemo(() => {
    if (!boardData?.tasks) return [];
    const q = cardSearch.trim().toLowerCase();
    const p = cardPathFilter.trim().toLowerCase();
    return boardData.tasks.filter((task) => {
      const rawStatus =
        task.status === undefined || task.status === null || task.status === '' ? '(未標註狀態)' : String(task.status);
      if (cardStatusFilter !== '__ALL__' && rawStatus !== cardStatusFilter) {
        return false;
      }
      if (p && !String(task.source_path || '').toLowerCase().includes(p)) {
        return false;
      }
      if (!q) return true;
      const haystack = [
        task.id,
        task.task_id,
        task.title,
        task.name,
        task.details,
        task.description,
        task.source_path,
        task.source_selector,
        rawStatus
      ]
        .filter(Boolean)
        .join(' ')
        .toLowerCase();
      return haystack.includes(q);
    });
  }, [boardData, cardSearch, cardStatusFilter, cardPathFilter]);

  const selectedWorkflowSummary = useMemo(() => {
    if (!selectedTarget) return null;
    return (
      listItems.find(
        (item) => item.sourceId === selectedTarget.sourceId && item.workflowId === selectedTarget.workflowId
      ) || null
    );
  }, [listItems, selectedTarget]);

  const handleNextBoardPage = () => {
    if (!selectedTarget || !boardData?.has_more || !boardData.tasks?.length) return;
    const nextOffset = (boardData.offset ?? boardOffset) + boardData.tasks.length;
    setBoardOffsetHistory((prev) => [...prev, boardData.offset ?? boardOffset]);
    fetchBoardPage({
      target: selectedTarget,
      offset: nextOffset,
      limit: boardPageLimit,
      previousMeta: boardData
    });
  };

  const handlePrevBoardPage = () => {
    if (!selectedTarget || boardOffsetHistory.length === 0) return;
    const prevOffset = boardOffsetHistory[boardOffsetHistory.length - 1];
    setBoardOffsetHistory((prev) => prev.slice(0, -1));
    fetchBoardPage({
      target: selectedTarget,
      offset: prevOffset,
      limit: boardPageLimit,
      previousMeta: boardData
    });
  };

  const handleNextManifestPage = () => {
    if (!selectedTarget || !manifestPage?.has_more || !manifestPage.files?.length) return;
    const nextOffset = (manifestPage.offset ?? manifestOffset) + manifestPage.files.length;
    setManifestOffsetHistory((prev) => [...prev, manifestPage.offset ?? manifestOffset]);
    fetchManifestPage({
      target: selectedTarget,
      offset: nextOffset,
      expectedManifestHash: readResult?.manifest_hash
    });
  };

  const handlePrevManifestPage = () => {
    if (!selectedTarget || manifestOffsetHistory.length === 0) return;
    const prevOffset = manifestOffsetHistory[manifestOffsetHistory.length - 1];
    setManifestOffsetHistory((prev) => prev.slice(0, -1));
    fetchManifestPage({
      target: selectedTarget,
      offset: prevOffset,
      expectedManifestHash: readResult?.manifest_hash
    });
  };

  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(290px, 340px) 1fr', gap: '16px', alignItems: 'start' }}>
      {/* Left Column: Published workflows & Explicit immutable revision selector */}
      <div style={{ display: 'flex', flexDirection: 'column', gap: '12px' }}>
        <div style={cardBoxStyle}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '10px' }}>
            <strong style={{ fontSize: '14px', color: '#0f172a' }}>已發布 Workflow 清單</strong>
            <button type="button" style={btnStyle} onClick={() => loadWorkflowList(null, false)} disabled={listLoading}>
              {listLoading ? '載入中...' : '重新整理'}
            </button>
          </div>
          <div style={{ fontSize: '12px', color: '#475569', marginBottom: '10px' }}>
            唯讀瀏覽不會修改來源工作或原生任務；點選項目即鎖定其目前發布修訂。
          </div>
          {listError && (
            <div style={{ padding: '8px', background: '#fef2f2', color: '#991b1b', borderRadius: '6px', fontSize: '12px', marginBottom: '8px' }}>
              {listError}
            </div>
          )}
          {!listLoading && !listError && listItems.length === 0 && (
            <div style={{ padding: '10px', background: '#f8fafc', color: '#475569', borderRadius: '6px', fontSize: '13px' }}>
              目前此專案尚無已發布的來源副本。
            </div>
          )}
          <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
            {listItems.map((item) => {
              const isSelected =
                selectedTarget?.sourceId === item.sourceId &&
                selectedTarget?.workflowId === item.workflowId &&
                selectedTarget?.sourceRevision === item.sourceRevision;
              return (
                <div
                  key={`${item.sourceId}::${item.workflowId}::${item.sourceRevision}`}
                  style={{
                    border: isSelected ? '2px solid #0f766e' : '1px solid #e2e8f0',
                    background: isSelected ? '#f0fdfa' : '#ffffff',
                    borderRadius: '6px',
                    padding: '10px'
                  }}
                >
                  <div style={{ display: 'flex', justifyContent: 'space-between', gap: '6px', alignItems: 'flex-start' }}>
                    <div style={{ fontWeight: 700, fontSize: '13px', color: '#0f172a', wordBreak: 'break-word' }}>
                      {item.title}
                    </div>
                    <span style={badgeStyle('#f1f5f9', '#334155', '#cbd5e1')}>{String(item.status)}</span>
                  </div>
                  <div style={{ fontSize: '12px', color: '#475569', marginTop: '4px', wordBreak: 'break-all' }}>
                    <div>source: {item.sourceId}</div>
                    <div>workflow: {item.workflowId}</div>
                    <div>head revision: {item.sourceRevision}</div>
                    {item.boardRevision !== null && <div>Board rev: #{item.boardRevision}</div>}
                  </div>
                  <div style={{ display: 'flex', gap: '6px', marginTop: '8px', flexWrap: 'wrap' }}>
                    <button
                      type="button"
                      style={isSelected ? primaryBtnStyle : btnStyle}
                      onClick={() =>
                        onSelectTarget({
                          sourceId: item.sourceId,
                          workflowId: item.workflowId,
                          sourceRevision: item.sourceRevision
                        })
                      }
                    >
                      {isSelected ? '目前檢視中' : '檢視此修訂'}
                    </button>
                    {onPrefillUpload && (
                      <button
                        type="button"
                        style={btnStyle}
                        onClick={() =>
                          onPrefillUpload({
                            sourceId: item.sourceId,
                            workflowId: item.workflowId,
                            expectedRevision: item.boardRevision ?? 0
                          })
                        }
                      >
                        帶入更新參數
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
          {listHasMore && (
            <div style={{ marginTop: '10px', display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <button
                type="button"
                style={btnStyle}
                disabled={listLoading}
                onClick={() => loadWorkflowList(listNextCursor, true)}
              >
                載入更多清單
              </button>
              {listCursor && <span style={{ fontSize: '11px', color: '#64748b' }}>已套用分頁游標</span>}
            </div>
          )}
        </div>

        {/* Explicit immutable revision selector */}
        <div style={cardBoxStyle}>
          <strong style={{ fontSize: '14px', color: '#0f172a', display: 'block', marginBottom: '8px' }}>
            指定不可變修訂版本
          </strong>
          <div style={{ fontSize: '12px', color: '#475569', marginBottom: '10px' }}>
            可明確輸入或切換已保存的歷史修訂 ID（staging 未啟用版本不可讀取）。
          </div>
          {selectedWorkflowSummary?.revisions && selectedWorkflowSummary.revisions.length > 0 && (
            <div style={{ marginBottom: '10px' }}>
              <label style={{ display: 'block', fontSize: '12px', color: '#334155', marginBottom: '4px' }}>
                已知已發布修訂快速切換
              </label>
              <select
                style={inputStyle}
                value={selectedTarget?.sourceRevision || ''}
                onChange={(e) => {
                  const rev = e.target.value;
                  if (!rev) return;
                  setFormRevision(rev);
                  onSelectTarget({
                    sourceId: selectedWorkflowSummary.sourceId,
                    workflowId: selectedWorkflowSummary.workflowId,
                    sourceRevision: rev
                  });
                }}
              >
                {selectedWorkflowSummary.revisions.map((rev) => (
                  <option key={rev} value={rev}>
                    {rev}
                  </option>
                ))}
              </select>
            </div>
          )}
          <form onSubmit={handleApplyExplicitRevision} style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
            <div>
              <label style={{ fontSize: '12px', color: '#334155', display: 'block', marginBottom: '2px' }}>source_id</label>
              <input
                style={inputStyle}
                value={formSourceId}
                onChange={(e) => setFormSourceId(e.target.value)}
                placeholder="例如 framework-sqlite"
              />
            </div>
            <div>
              <label style={{ fontSize: '12px', color: '#334155', display: 'block', marginBottom: '2px' }}>workflow_id</label>
              <input
                style={inputStyle}
                value={formWorkflowId}
                onChange={(e) => setFormWorkflowId(e.target.value)}
                placeholder="例如 WF-001"
              />
            </div>
            <div>
              <label style={{ fontSize: '12px', color: '#334155', display: 'block', marginBottom: '2px' }}>source_revision</label>
              <input
                style={inputStyle}
                value={formRevision}
                onChange={(e) => setFormRevision(e.target.value)}
                placeholder="例如 logical-0001 或 Git commit"
              />
            </div>
            {formValidationError && (
              <div style={{ fontSize: '12px', color: '#b91c1c' }}>{formValidationError}</div>
            )}
            <button type="submit" style={primaryBtnStyle}>
              讀取指定修訂
            </button>
          </form>
        </div>
      </div>

      {/* Right Column: Fixed-version metadata, task cards, diagnostics, manifest & verified download */}
      <div style={{ display: 'flex', flexDirection: 'column', gap: '12px', minWidth: 0 }}>
        {!selectedTarget ? (
          <div style={cardBoxStyle}>
            <div style={{ fontSize: '14px', color: '#334155', fontWeight: 600 }}>尚未選擇來源修訂版本</div>
            <div style={{ fontSize: '13px', color: '#64748b', marginTop: '6px' }}>
              請從左側清單選擇已發布的 workflow，或於「指定不可變修訂版本」填入 source_id、workflow_id 與 source_revision。
            </div>
          </div>
        ) : (
          <>
            {/* Pinned version header */}
            <div style={cardBoxStyle}>
              <div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: '8px', alignItems: 'center' }}>
                <div>
                  <div style={{ fontSize: '16px', fontWeight: 700, color: '#0f172a' }}>
                    {readResult?.workflow?.title || selectedTarget.workflowId}
                  </div>
                  <div style={{ fontSize: '12px', color: '#475569', marginTop: '4px', wordBreak: 'break-all' }}>
                    鎖定版本：{selectedTarget.sourceId} / {selectedTarget.workflowId} @{' '}
                    <strong>{selectedTarget.sourceRevision}</strong>
                  </div>
                </div>
                <div style={{ display: 'flex', gap: '6px', flexWrap: 'wrap', alignItems: 'center' }}>
                  {readResult?.workflow?.status !== undefined && (
                    <span style={badgeStyle('#eef2ff', '#3730a3', '#c7d2fe')}>
                      來源狀態：{String(readResult.workflow.status)}
                    </span>
                  )}
                  {readResult?.revision !== undefined && (
                    <span style={badgeStyle('#f1f5f9', '#0f172a', '#cbd5e1')}>
                      Board Revision #{readResult.revision}
                    </span>
                  )}
                  {readResult?.complete !== undefined && (
                    <span
                      style={
                        readResult.complete
                          ? badgeStyle('#ecfdf5', '#065f46', '#a7f3d0')
                          : badgeStyle('#fef2f2', '#991b1b', '#fecaca')
                      }
                    >
                      {readResult.complete ? '位元組完整 (complete: true)' : '位元組不完整 (complete: false)'}
                    </span>
                  )}
                </div>
              </div>

              {readLoading && <div style={{ fontSize: '13px', color: '#475569', marginTop: '8px' }}>正在讀取固定版本中繼資料...</div>}
              {readError && (
                <div style={{ marginTop: '8px', padding: '10px', background: '#fef2f2', color: '#991b1b', borderRadius: '6px', fontSize: '13px' }}>
                  讀取版本失敗（可能資料集缺漏、尚未發布或處於 staging）：{readError}
                </div>
              )}

              {readResult && (
                <div style={{ marginTop: '10px', paddingTop: '10px', borderTop: '1px solid #e2e8f0', fontSize: '12px', color: '#334155' }}>
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: '14px', alignItems: 'center' }}>
                    <span style={{ wordBreak: 'break-all' }}>
                      <strong>manifest_hash:</strong> {readResult.manifest_hash || '(未提供)'}
                    </span>
                    <span>
                      <strong>檔案數:</strong> {readResult.file_count ?? readResult.manifest_file_count ?? manifestPage?.total ?? '—'}
                    </span>
                    {readResult.manifest_bytes !== undefined && (
                      <span>
                        <strong>Manifest 位元組:</strong> {formatByteSize(readResult.manifest_bytes)}
                      </span>
                    )}
                    <button type="button" style={btnStyle} onClick={handleVerifyFullManifest}>
                      驗證完整 Manifest 雜湊
                    </button>
                  </div>
                  {manifestVerifyState && (
                    <div
                      style={{
                        marginTop: '8px',
                        padding: '8px',
                        borderRadius: '6px',
                        background:
                          manifestVerifyState.status === 'verified'
                            ? '#ecfdf5'
                            : manifestVerifyState.status === 'failed'
                            ? '#fef2f2'
                            : '#f8fafc',
                        color:
                          manifestVerifyState.status === 'verified'
                            ? '#065f46'
                            : manifestVerifyState.status === 'failed'
                            ? '#991b1b'
                            : '#334155'
                      }}
                    >
                      {manifestVerifyState.message}
                    </div>
                  )}
                </div>
              )}
            </div>

            {/* File verification / preview banner */}
            {(fileBusyPath || fileActionMessage || fileActionError) && (
              <div style={cardBoxStyle}>
                {fileBusyPath && (
                  <div style={{ fontSize: '13px', color: '#0f766e', fontWeight: 600 }}>
                    正在分批讀取並驗證 SHA-256：{fileBusyPath}
                    {fileProgress
                      ? ` (${fileProgress.receivedChunks}/${fileProgress.totalChunks} 區塊，${formatByteSize(fileProgress.receivedBytes)} / ${formatByteSize(fileProgress.totalBytes)})`
                      : ''}
                  </div>
                )}
                {fileActionMessage && (
                  <div style={{ fontSize: '13px', color: '#065f46', marginTop: fileBusyPath ? '6px' : 0 }}>
                    {fileActionMessage}
                  </div>
                )}
                {fileActionError && (
                  <div style={{ fontSize: '13px', color: '#991b1b', marginTop: fileBusyPath ? '6px' : 0 }}>
                    {fileActionError}
                  </div>
                )}
              </div>
            )}

            {previewDoc && (
              <div style={cardBoxStyle}>
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '8px', flexWrap: 'wrap', gap: '8px' }}>
                  <div>
                    <strong style={{ fontSize: '14px', color: '#0f172a' }}>已驗證原文預覽：{previewDoc.path}</strong>
                    <div style={{ fontSize: '12px', color: '#475569' }}>
                      {previewDoc.size} bytes · {previewDoc.chunkCount} chunks · mode {previewDoc.mode} · {previewDoc.sha256}
                    </div>
                  </div>
                  <button type="button" style={btnStyle} onClick={() => { fileSelection.current++; setPreviewDoc(null); setFileBusyPath(''); setFileActionMessage(''); }}>
                    關閉預覽
                  </button>
                </div>
                {previewDoc.utf8Warning ? (
                  <div style={{ padding: '10px', background: '#fffbeb', color: '#92400e', borderRadius: '6px', fontSize: '13px' }}>
                    {previewDoc.utf8Warning}
                  </div>
                ) : (
                  <VerifiedDocument key={previewDoc.path} document={previewDoc} onOpen={file => handleDownloadOrPreviewFile(file, 'preview')}/>
                )}
              </div>
            )}

            {/* Sub-tabs: Board vs Manifest */}
            <div style={{ display: 'flex', gap: '8px' }}>
              <button
                type="button"
                style={activeTab === 'board' ? primaryBtnStyle : btnStyle}
                onClick={() => setActiveTab('board')}
              >
                任務卡片與投影診斷 ({boardData?.total ?? '—'})
              </button>
              <button
                type="button"
                style={activeTab === 'manifest' ? primaryBtnStyle : btnStyle}
                onClick={() => setActiveTab('manifest')}
              >
                Manifest 檔案與驗證下載 ({manifestPage?.total ?? readResult?.file_count ?? '—'})
              </button>
            </div>

            {activeTab === 'board' && (
              <div style={cardBoxStyle}>
                {boardLoading && <div style={{ fontSize: '13px', color: '#475569', marginBottom: '8px' }}>正在載入固定版本任務看板...</div>}
                {boardError && (
                  <div style={{ padding: '10px', background: '#fef2f2', color: '#991b1b', borderRadius: '6px', fontSize: '13px', marginBottom: '10px' }}>
                    {boardError}
                  </div>
                )}

                {boardData && (
                  <>
                    {/* Projection status & diagnostics */}
                    <div
                      style={{
                        padding: '10px',
                        borderRadius: '6px',
                        marginBottom: '12px',
                        background: boardData.projection_complete === false ? '#fffbeb' : '#f8fafc',
                        border: boardData.projection_complete === false ? '1px solid #f59e0b' : '1px solid #e2e8f0'
                      }}
                    >
                      <div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: '8px', alignItems: 'center' }}>
                        <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap', alignItems: 'center' }}>
                          {boardData.projection_complete === false ? (
                            <span style={badgeStyle('#fef3c7', '#92400e', '#f59e0b')}>
                              投影不完整 (projection_complete: false)
                            </span>
                          ) : (
                            <span style={badgeStyle('#ecfdf5', '#065f46', '#a7f3d0')}>
                              投影完整 (projection_complete: true)
                            </span>
                          )}
                          {boardData.projection_version !== undefined && (
                            <span style={{ fontSize: '12px', color: '#475569' }}>
                              projection_version: {String(boardData.projection_version)}
                            </span>
                          )}
                          <span style={{ fontSize: '12px', color: '#475569' }}>
                            總辨認任務數：{boardData.total ?? boardData.tasks.length}（已確認原始狀態不轉為原生流程）
                          </span>
                        </div>
                        <span style={{ fontSize: '12px', color: '#475569' }}>
                          診斷問題數：{boardData.issue_count ?? boardData.diagnostics.length}
                        </span>
                      </div>

                      {boardData.projection_complete === false && (
                        <div style={{ fontSize: '12px', color: '#92400e', marginTop: '6px' }}>
                          部分定義未支援、格式錯誤、超過上限或存在衝突，目前僅顯示可解析的部份結果；請勿將 0 筆或少筆視為完整無誤的看板。
                        </div>
                      )}

                      {boardData.diagnostics.length > 0 && (
                        <details open={boardData.projection_complete === false} style={{ marginTop: '8px' }}>
                          <summary style={{ cursor: 'pointer', fontSize: '12px', fontWeight: 700, color: '#92400e' }}>
                            檢視投影診斷明細（顯示 {boardData.diagnostics.length} 筆，共 {boardData.issue_count ?? boardData.diagnostics.length} 筆）
                          </summary>
                          <div style={{ display: 'flex', flexDirection: 'column', gap: '6px', marginTop: '8px' }}>
                            {boardData.diagnostics.map((diag, idx) => (
                              <div
                                key={idx}
                                style={{
                                  padding: '6px 8px',
                                  background: '#ffffff',
                                  border: '1px solid #fcd34d',
                                  borderRadius: '4px',
                                  fontSize: '12px'
                                }}
                              >
                                <div style={{ fontWeight: 600, color: '#78350f' }}>
                                  [{diag.severity || 'issue'}] {diag.code || 'diagnostic'}{' '}
                                  {diag.path ? `· ${diag.path}` : ''}{' '}
                                  {diag.source_selector ? `(${diag.source_selector})` : ''}
                                </div>
                                <div style={{ color: '#451a03', marginTop: '2px' }}>{diag.message || JSON.stringify(diag)}</div>
                              </div>
                            ))}
                          </div>
                        </details>
                      )}
                    </div>

                    {/* Filter & pagination controls */}
                    <div style={{ display: 'grid', gridTemplateColumns: '2fr 1fr 1fr auto', gap: '8px', marginBottom: '12px' }}>
                      <input
                        style={inputStyle}
                        value={cardSearch}
                        onChange={(e) => setCardSearch(e.target.value)}
                        placeholder="搜尋目前頁面卡片標題、ID、內容或 selector"
                      />
                      <select
                        style={inputStyle}
                        value={cardStatusFilter}
                        onChange={(e) => setCardStatusFilter(e.target.value)}
                      >
                        <option value="__ALL__">全部原始狀態</option>
                        {loadedStatuses.map((st) => (
                          <option key={st} value={st}>
                            {st}
                          </option>
                        ))}
                      </select>
                      <input
                        style={inputStyle}
                        value={cardPathFilter}
                        onChange={(e) => setCardPathFilter(e.target.value)}
                        placeholder="依來源路徑篩選"
                      />
                      <select
                        style={inputStyle}
                        value={boardPageLimit}
                        onChange={(e) => {
                          const nextLimit = Number(e.target.value);
                          setBoardPageLimit(nextLimit);
                          setBoardOffsetHistory([]);
                          fetchBoardPage({
                            target: selectedTarget,
                            offset: 0,
                            limit: nextLimit,
                            previousMeta: boardData
                          });
                        }}
                      >
                        {[10, 20, 50].filter((n) => n <= (limits.maxBoardPage || 50)).map((n) => (
                          <option key={n} value={n}>
                            每頁最多 {n} 筆
                          </option>
                        ))}
                      </select>
                    </div>

                    {/* Empty vs partial notice */}
                    {boardData.tasks.length === 0 ? (
                      <div style={{ padding: '14px', background: '#f8fafc', borderRadius: '6px', fontSize: '13px', color: '#475569' }}>
                        {boardData.projection_complete === false
                          ? '此頁無可顯示任務卡片，且投影未完成（請檢查上方診斷訊息或切換至 Manifest 檢視原始檔案）。'
                          : '已確認此修訂版本的任務數量為 0 筆（資料集存在且投影完成）。'}
                      </div>
                    ) : filteredTasks.length === 0 ? (
                      <div style={{ padding: '14px', background: '#f8fafc', borderRadius: '6px', fontSize: '13px', color: '#475569' }}>
                        目前頁面共 {boardData.tasks.length} 筆卡片，但沒有符合篩選條件的項目。
                      </div>
                    ) : (
                      <div style={{ display: 'flex', flexDirection: 'column', gap: '10px' }}>
                        {filteredTasks.map((task, idx) => {
                          const rawStatus =
                            task.status === undefined || task.status === null || task.status === ''
                              ? '(missing status)'
                              : String(task.status);
                          const title = task.title || task.name || task.id || task.task_id || `Task #${idx + 1}`;
                          const details = task.details ?? task.description ?? task.summary ?? '';
                          const deps = Array.isArray(task.dependencies) ? task.dependencies : [];
                          return (
                            <div
                              key={`${task.id || task.task_id || idx}::${task.source_path || ''}::${task.source_selector || ''}`}
                              style={{ border: '1px solid #e2e8f0', borderRadius: '6px', padding: '12px', background: '#ffffff' }}
                            >
                              <div style={{ display: 'flex', justifyContent: 'space-between', gap: '8px', flexWrap: 'wrap', alignItems: 'flex-start' }}>
                                <div>
                                  <div style={{ fontWeight: 700, fontSize: '14px', color: '#0f172a' }}>{title}</div>
                                  {(task.id || task.task_id) && (
                                    <div style={{ fontSize: '12px', color: '#64748b' }}>ID: {task.id || task.task_id}</div>
                                  )}
                                </div>
                                <span style={badgeStyle('#f1f5f9', '#1e293b', '#cbd5e1')}>原始狀態：{rawStatus}</span>
                              </div>

                              {task.result_summary && <p>成果 · {task.result_summary}</p>}
                              {task.deferred_reason && <p>延期原因 · {task.deferred_reason}</p>}
                              {task.owner_skill && <p>負責 skill · {task.owner_skill}</p>}
                              {details && (
                                <div style={{ fontSize: '13px', color: '#334155', marginTop: '8px', whiteSpace: 'pre-wrap', wordBreak: 'break-word' }}>
                                  {details}
                                  {task.details_truncated && (
                                    <span style={{ marginLeft: '6px', color: '#b45309', fontSize: '12px', fontWeight: 600 }}>
                                      [顯示欄位已截斷，請檢視或下載原文取得完整內容]
                                    </span>
                                  )}
                                </div>
                              )}

                              <div style={{ fontSize: '12px', color: '#475569', marginTop: '8px', display: 'flex', flexWrap: 'wrap', gap: '12px' }}>
                                {task.source_path && <span>source_path: {task.source_path}</span>}
                                {task.source_selector && <span>selector: {task.source_selector}</span>}
                                {task.identity_basis && <span>identity_basis: {task.identity_basis}</span>}
                              </div>

                              {deps.length > 0 && (
                                <div style={{ fontSize: '12px', color: '#475569', marginTop: '6px' }}>
                                  相依項目 ({deps.length})：{deps.join(', ')}
                                </div>
                              )}

                              <div style={{ display: 'flex', gap: '8px', marginTop: '10px', flexWrap: 'wrap', alignItems: 'center' }}>
                                {task.source_path && (
                                  <>
                                    <button
                                      type="button"
                                      style={btnStyle}
                                      disabled={Boolean(fileBusyPath)}
                                      onClick={() => handleDownloadOrPreviewFile(task.source_path, 'preview')}
                                    >
                                      驗證並預覽原文
                                    </button>
                                    <button
                                      type="button"
                                      style={btnStyle}
                                      disabled={Boolean(fileBusyPath)}
                                      onClick={() => handleDownloadOrPreviewFile(task.source_path, 'download')}
                                    >
                                      驗證並下載原文
                                    </button>
                                  </>
                                )}
                                {task.metadata && Object.keys(task.metadata).length > 0 && (
                                  <details>
                                    <summary style={{ cursor: 'pointer', fontSize: '12px', color: '#334155' }}>保留 metadata</summary>
                                    <pre style={{ margin: '6px 0 0', fontSize: '11px', background: '#f8fafc', padding: '8px', borderRadius: '4px', overflow: 'auto' }}>
                                      {JSON.stringify(task.metadata, null, 2)}
                                    </pre>
                                  </details>
                                )}
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    )}

                    {/* Board offset pagination */}
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginTop: '12px', paddingTop: '10px', borderTop: '1px solid #e2e8f0' }}>
                      <div style={{ fontSize: '12px', color: '#475569' }}>
                        目前 offset: {boardData.offset} · 本頁筆數: {boardData.tasks.length} · 總筆數: {boardData.total ?? '—'}
                        {boardData.has_more ? ' · 尚有下一頁' : ' · 已達末頁'}
                      </div>
                      <div style={{ display: 'flex', gap: '8px' }}>
                        <button
                          type="button"
                          style={btnStyle}
                          disabled={boardLoading || boardOffsetHistory.length === 0}
                          onClick={handlePrevBoardPage}
                        >
                          上一頁
                        </button>
                        <button
                          type="button"
                          style={btnStyle}
                          disabled={boardLoading || !boardData.has_more || boardData.tasks.length === 0}
                          onClick={handleNextBoardPage}
                        >
                          下一頁
                        </button>
                      </div>
                    </div>
                  </>
                )}
              </div>
            )}

            {activeTab === 'manifest' && (
              <div style={cardBoxStyle}>
                {manifestLoading && <div style={{ fontSize: '13px', color: '#475569', marginBottom: '8px' }}>正在載入 Manifest 檔案清單...</div>}
                {manifestError && (
                  <div style={{ padding: '10px', background: '#fef2f2', color: '#991b1b', borderRadius: '6px', fontSize: '13px', marginBottom: '10px' }}>
                    {manifestError}
                  </div>
                )}

                {manifestPage && (
                  <>
                    {manifestPage.files.length === 0 ? (
                      <div style={{ fontSize: '13px', color: '#475569' }}>此版本 Manifest 未包含任何檔案。</div>
                    ) : (
                      <div style={{ overflowX: 'auto' }}>
                        <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: '12px' }}>
                          <thead>
                            <tr style={{ textAlign: 'left', borderBottom: '2px solid #e2e8f0', color: '#334155' }}>
                              <th style={{ padding: '8px 6px' }}>路徑</th>
                              <th style={{ padding: '8px 6px' }}>Mode</th>
                              <th style={{ padding: '8px 6px' }}>大小</th>
                              <th style={{ padding: '8px 6px' }}>區塊數</th>
                              <th style={{ padding: '8px 6px' }}>SHA-256</th>
                              <th style={{ padding: '8px 6px' }}>驗證操作</th>
                            </tr>
                          </thead>
                          {Object.entries(Object.groupBy(manifestPage.files, file => fileGroup(file.path))).map(([group, files]) => <tbody key={group}>
                            <tr><th scope="rowgroup" colSpan={6}>{group}</th></tr>
                            {files.map((file) => {
                              const chunkCount = file.size === 0 ? 0 : Math.ceil(file.size / limits.chunkSize);
                              return (
                                <tr key={file.path} style={{ borderBottom: '1px solid #f1f5f9' }}>
                                  <td style={{ padding: '8px 6px', fontWeight: 600, wordBreak: 'break-all' }}>{file.path}</td>
                                  <td style={{ padding: '8px 6px', fontFamily: 'monospace' }}>{file.mode}</td>
                                  <td style={{ padding: '8px 6px', whiteSpace: 'nowrap' }}>{formatByteSize(file.size)} ({file.size})</td>
                                  <td style={{ padding: '8px 6px' }}>{chunkCount}</td>
                                  <td style={{ padding: '8px 6px', fontFamily: 'monospace', wordBreak: 'break-all' }}>{file.sha256}</td>
                                  <td style={{ padding: '8px 6px', whiteSpace: 'nowrap' }}>
                                    <div style={{ display: 'flex', gap: '6px' }}>
                                      <button
                                        type="button"
                                        style={btnStyle}
                                        disabled={Boolean(fileBusyPath)}
                                        onClick={() => handleDownloadOrPreviewFile(file, 'preview')}
                                      >
                                        預覽
                                      </button>
                                      <button
                                        type="button"
                                        style={primaryBtnStyle}
                                        disabled={Boolean(fileBusyPath)}
                                        onClick={() => handleDownloadOrPreviewFile(file, 'download')}
                                      >
                                        驗證下載
                                      </button>
                                    </div>
                                  </td>
                                </tr>
                              );
                            })}
                          </tbody>)}
                        </table>
                      </div>
                    )}

                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginTop: '12px', paddingTop: '10px', borderTop: '1px solid #e2e8f0' }}>
                      <div style={{ fontSize: '12px', color: '#475569' }}>
                        offset: {manifestPage.offset} · 本頁檔案: {manifestPage.files.length} · 總檔案數: {manifestPage.total ?? '—'}
                      </div>
                      <div style={{ display: 'flex', gap: '8px' }}>
                        <button
                          type="button"
                          style={btnStyle}
                          disabled={manifestLoading || manifestOffsetHistory.length === 0}
                          onClick={handlePrevManifestPage}
                        >
                          上一頁
                        </button>
                        <button
                          type="button"
                          style={btnStyle}
                          disabled={manifestLoading || !manifestPage.has_more || manifestPage.files.length === 0}
                          onClick={handleNextManifestPage}
                        >
                          下一頁
                        </button>
                      </div>
                    </div>
                  </>
                )}
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
