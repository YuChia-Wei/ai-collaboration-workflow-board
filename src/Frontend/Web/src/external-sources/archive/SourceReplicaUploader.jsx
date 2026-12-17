import React, { useEffect, useMemo, useState } from 'react';
import {
  DEFAULT_LIMITS,
  canonicalJson,
  createOperationId,
  decodeUtf8Strict,
  encodeUtf8,
  formatByteSize,
  packChunkPutEnvelopes,
  sha256Hex,
  splitBytesIntoChunks,
  validateAsciiId,
  validateManifest,
  validateRelativePath,
  valueDigest
} from './sourceReplicaProtocol.js';
import {
  buildCommandEnvelope,
  executeCommandWithReconciliation,
  getOperationStatus
} from './sourceReplicaClient.js';

const cardStyle = {
  border: '1px solid #cbd5e1',
  borderRadius: '8px',
  background: '#ffffff',
  padding: '16px'
};

const inputStyle = {
  padding: '6px 10px',
  borderRadius: '6px',
  border: '1px solid #cbd5e1',
  fontSize: '13px',
  width: '100%',
  boxSizing: 'border-box'
};

const btnStyle = {
  padding: '7px 14px',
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

function stripSharedRootPrefix(rawPaths) {
  if (rawPaths.length === 0) return rawPaths;
  const firstSegments = rawPaths.map((p) => p.split('/')[0]);
  const first = firstSegments[0];
  if (first && rawPaths.every((p) => p.includes('/') && p.startsWith(`${first}/`))) {
    return rawPaths.map((p) => p.slice(first.length + 1));
  }
  return rawPaths;
}

export default function SourceReplicaUploader({
  product,
  canPlan,
  limits = DEFAULT_LIMITS,
  prefillTarget,
  onActivated
}) {
  const projectId = product?.id || '';

  const [sourceId, setSourceId] = useState(prefillTarget?.sourceId || 'local-files');
  const [workflowId, setWorkflowId] = useState(prefillTarget?.workflowId || 'WF-001');
  const [sourceRevision, setSourceRevision] = useState('');
  const [workflowTitle, setWorkflowTitle] = useState('Local Workflow');
  const [workflowStatus, setWorkflowStatus] = useState('active');
  const [expectedRevision, setExpectedRevision] = useState(
    Number.isSafeInteger(prefillTarget?.expectedRevision) ? prefillTarget.expectedRevision : 0
  );

  // Manifest JSON input (optional: when provided, strict verification against local files runs)
  const [manifestJsonText, setManifestJsonText] = useState('');
  const [expectedManifestHashFromJson, setExpectedManifestHashFromJson] = useState('');
  const [manifestParseError, setManifestParseError] = useState('');
  const [parsedExternalManifest, setParsedExternalManifest] = useState(null);

  // Local uploaded raw byte entries: [{ id, path, bytes, size, sha256, chunkCount, mode }]
  const [localFiles, setLocalFiles] = useState([]);
  const [readingFiles, setReadingFiles] = useState(false);
  const [fileReadError, setFileReadError] = useState('');

  // Stage + Activate execution state (retaining exact request envelopes)
  const [steps, setSteps] = useState([]);
  const [running, setRunning] = useState(false);
  const [runOutcome, setRunOutcome] = useState(null); // { status: 'accepted' | 'rejected' | 'unknown', message }

  useEffect(() => {
    if (!prefillTarget) return;
    if (prefillTarget.sourceId) setSourceId(prefillTarget.sourceId);
    if (prefillTarget.workflowId) setWorkflowId(prefillTarget.workflowId);
    if (Number.isSafeInteger(prefillTarget.expectedRevision)) {
      setExpectedRevision(prefillTarget.expectedRevision);
    }
  }, [prefillTarget]);

  const hasActiveRun = steps.length > 0;

  const handleManifestJsonChange = (text) => {
    setManifestJsonText(text);
    setManifestParseError('');
    setExpectedManifestHashFromJson('');
    if (!text.trim()) {
      setParsedExternalManifest(null);
      return;
    }
    try {
      const raw = JSON.parse(text);
      // Support raw manifest object or command/payload wrapper
      const innerManifest = raw?.payload?.manifest || raw?.manifest || raw;
      const maybeHash = raw?.payload?.manifest_hash || raw?.manifest_hash || '';
      const maybeSourceId = raw?.payload?.source_id || innerManifest?.source?.id;
      const maybeWorkflowId = raw?.payload?.workflow_id || innerManifest?.workflow?.id;
      const maybeRevision = raw?.payload?.source_revision;
      if (maybeSourceId && typeof maybeSourceId === 'string') setSourceId(maybeSourceId);
      if (maybeWorkflowId && typeof maybeWorkflowId === 'string') setWorkflowId(maybeWorkflowId);
      if (maybeRevision && typeof maybeRevision === 'string') setSourceRevision(maybeRevision);
      if (typeof innerManifest?.workflow?.title === 'string') setWorkflowTitle(innerManifest.workflow.title);
      if (typeof innerManifest?.workflow?.status === 'string') setWorkflowStatus(innerManifest.workflow.status);
      if (typeof raw?.expected_revision === 'number' && Number.isSafeInteger(raw.expected_revision)) {
        setExpectedRevision(raw.expected_revision);
      }
      setExpectedManifestHashFromJson(typeof maybeHash === 'string' ? maybeHash : '');
      setParsedExternalManifest(innerManifest);
    } catch (err) {
      setParsedExternalManifest(null);
      setManifestParseError(`Manifest JSON 解析失敗：${err.message}`);
    }
  };

  const handleManifestFileUpload = async (e) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    try {
      const buf = await file.arrayBuffer();
      const text = decodeUtf8Strict(new Uint8Array(buf));
      handleManifestJsonChange(text);
    } catch (err) {
      setManifestParseError(`讀取 Manifest JSON 失敗（必須為有效 UTF-8）：${err.message}`);
    }
  };

  const handleLocalFilesSelected = async (fileList) => {
    const picked = Array.from(fileList || []);
    if (picked.length === 0) return;
    setReadingFiles(true);
    setFileReadError('');
    try {
      const rawPaths = picked.map((f) => {
        const rel = f.webkitRelativePath && f.webkitRelativePath.length > 0 ? f.webkitRelativePath : f.name;
        return rel.replace(/\\/g, '/').replace(/^\/+/, '');
      });
      const normalizedPaths = stripSharedRootPrefix(rawPaths);

      const records = [];
      for (let i = 0; i < picked.length; i += 1) {
        const file = picked[i];
        const path = normalizedPaths[i];
        const buf = await file.arrayBuffer();
        const bytes = new Uint8Array(buf);
        const hash = await sha256Hex(bytes);
        records.push({
          id: `${path}::${i}`,
          path,
          bytes,
          size: bytes.length,
          sha256: hash,
          chunkCount: bytes.length === 0 ? 0 : Math.ceil(bytes.length / limits.chunkSize),
          mode: '100644'
        });
      }

      setLocalFiles((prev) => {
        const byPath = new Map(prev.map((item) => [item.path, item]));
        for (const rec of records) {
          byPath.set(rec.path, rec);
        }
        return Array.from(byPath.values());
      });
    } catch (err) {
      setFileReadError(`讀取本地檔案失敗：${err.message}`);
    } finally {
      setReadingFiles(false);
    }
  };

  const updateLocalFilePath = (id, nextPath) => {
    setLocalFiles((prev) => prev.map((f) => (f.id === id ? { ...f, path: nextPath } : f)));
  };

  const removeLocalFile = (id) => {
    setLocalFiles((prev) => prev.filter((f) => f.id !== id));
  };

  // Build candidate manifest and verify everything locally before any command
  const verification = useMemo(() => {
    const errors = [];
    const sErr = validateAsciiId(sourceId.trim(), 'source_id');
    const wErr = validateAsciiId(workflowId.trim(), 'workflow_id');
    const rErr = validateAsciiId(sourceRevision.trim(), 'source_revision');
    if (sErr) errors.push(sErr);
    if (wErr) errors.push(wErr);
    if (rErr) errors.push(rErr);

    if (!Number.isSafeInteger(expectedRevision) || expectedRevision < 0) {
      errors.push('expected_revision 必須為非負整數（新 workflow 預設為 0）');
    }

    if (manifestParseError) {
      errors.push(manifestParseError);
    }

    const localByPath = new Map();
    for (const lf of localFiles) {
      const pErr = validateRelativePath(lf.path);
      if (pErr) {
        errors.push(`本地檔案路徑不合法：${pErr}`);
      } else if (localByPath.has(lf.path)) {
        errors.push(`本地檔案路徑重複：${lf.path}`);
      } else {
        localByPath.set(lf.path, lf);
      }
    }

    let candidateManifest = null;
    const matchedEntries = [];

    if (parsedExternalManifest) {
      // Preserve unknown fields inside manifest, source, workflow, and file records
      candidateManifest = {
        ...parsedExternalManifest,
        source:
          parsedExternalManifest.source && typeof parsedExternalManifest.source === 'object'
            ? { ...parsedExternalManifest.source }
            : { id: sourceId.trim() },
        workflow:
          parsedExternalManifest.workflow && typeof parsedExternalManifest.workflow === 'object'
            ? { ...parsedExternalManifest.workflow }
            : { id: workflowId.trim(), title: workflowTitle, status: workflowStatus }
      };

      const manifestFiles = Array.isArray(parsedExternalManifest.files) ? parsedExternalManifest.files : [];
      for (let i = 0; i < manifestFiles.length; i += 1) {
        const mf = manifestFiles[i];
        const lf = localByPath.get(mf?.path);
        let status = 'ok';
        let detail = '大小與 SHA-256 相符';
        if (!lf) {
          status = 'missing';
          detail = '尚未選取對應本地檔案';
          errors.push(`Manifest 檔案缺少本地位元組：${mf?.path || `files[${i}]`}`);
        } else {
          if (lf.size !== mf.size) {
            status = 'mismatch';
            detail = `大小不符（Manifest: ${mf.size}，本地: ${lf.size}）`;
            errors.push(`${mf.path}: ${detail}`);
          } else if (lf.sha256 !== mf.sha256) {
            status = 'mismatch';
            detail = `SHA-256 不符（Manifest: ${mf.sha256}，本地: ${lf.sha256}）`;
            errors.push(`${mf.path}: ${detail}`);
          }
        }
        matchedEntries.push({
          path: mf?.path || `files[${i}]`,
          expectedSize: mf?.size,
          actualSize: lf?.size ?? null,
          expectedSha256: mf?.sha256,
          actualSha256: lf?.sha256 ?? null,
          chunkCount: lf?.chunkCount ?? (Number.isSafeInteger(mf?.size) && mf.size > 0 ? Math.ceil(mf.size / limits.chunkSize) : 0),
          status,
          detail,
          localRecord: lf || null
        });
      }
    } else {
      const builtFiles = localFiles.map((lf) => ({
        path: lf.path,
        mode: lf.mode,
        size: lf.size,
        sha256: lf.sha256
      }));
      candidateManifest = {
        source: { id: sourceId.trim() },
        workflow: {
          id: workflowId.trim(),
          title: workflowTitle,
          status: workflowStatus
        },
        files: builtFiles
      };
      for (const lf of localFiles) {
        matchedEntries.push({
          path: lf.path,
          expectedSize: lf.size,
          actualSize: lf.size,
          expectedSha256: lf.sha256,
          actualSha256: lf.sha256,
          chunkCount: lf.chunkCount,
          status: 'ok',
          detail: '將依本地原始位元組寫入 Manifest',
          localRecord: lf
        });
      }
    }

    const manifestValidation = validateManifest(candidateManifest, workflowId.trim(), limits);
    if (!manifestValidation.valid) {
      errors.push(...manifestValidation.errors);
    }

    return {
      ready: canPlan && Boolean(projectId) && errors.length === 0,
      errors,
      candidateManifest,
      manifestValidation,
      matchedEntries
    };
  }, [
    canPlan,
    projectId,
    sourceId,
    workflowId,
    sourceRevision,
    workflowTitle,
    workflowStatus,
    expectedRevision,
    manifestParseError,
    parsedExternalManifest,
    localFiles,
    limits
  ]);

  const [computedManifestHash, setComputedManifestHash] = useState('');
  const [hashVerifyError, setHashVerifyError] = useState('');

  useEffect(() => {
    let cancelled = false;
    async function computeHash() {
      setHashVerifyError('');
      if (!verification.candidateManifest) {
        setComputedManifestHash('');
        return;
      }
      try {
        const digest = await valueDigest(verification.candidateManifest);
        if (cancelled) return;
        setComputedManifestHash(digest);
        if (expectedManifestHashFromJson && digest !== expectedManifestHashFromJson) {
          setHashVerifyError(
            `提供的 manifest_hash (${expectedManifestHashFromJson}) 與 canonical JSON 計算結果 (${digest}) 不符`
          );
        }
      } catch (err) {
        if (!cancelled) {
          setComputedManifestHash('');
          setHashVerifyError(err.message);
        }
      }
    }
    computeHash();
    return () => {
      cancelled = true;
    };
  }, [verification.candidateManifest, expectedManifestHashFromJson]);

  const runStepList = async (stepList, startIndex, checkFirstOnStartIndex) => {
    setRunning(true);
    setRunOutcome(null);
    let working = stepList.map((s) => ({ ...s }));

    for (let i = startIndex; i < working.length; i += 1) {
      const currentStep = working[i];
      if (currentStep.status === 'accepted') {
        continue;
      }

      const checkOperationFirst = i === startIndex ? checkFirstOnStartIndex : false;
      working[i] = {
        ...currentStep,
        status: 'running',
        message: checkOperationFirst
          ? `重試前先以 operation.get 查詢 ${currentStep.envelope.operation_id}...`
          : '正在送出命令...'
      };
      setSteps([...working]);

      const result = await executeCommandWithReconciliation({
        projectId,
        envelope: currentStep.envelope,
        checkOperationFirst
      });

      if (result.outcome === 'accepted') {
        working[i] = {
          ...currentStep,
          status: 'accepted',
          receipt: result.receipt,
          message: result.reconciledViaOperationGet
            ? '透過 operation.get 確認已成功接收 (accepted)'
            : '已確認接收 (accepted)'
        };
        setSteps([...working]);
        continue;
      }

      if (result.outcome === 'rejected') {
        working[i] = {
          ...currentStep,
          status: 'rejected',
          receipt: result.receipt,
          message: result.message || '伺服器拒絕操作 (rejected)'
        };
        setSteps([...working]);
        setRunning(false);
        setRunOutcome({
          status: 'rejected',
          message: `步驟「${currentStep.label}」遭拒絕：${result.message || 'rejected'}。已保留先前的已發布版本，未執行啟用。`
        });
        return;
      }

      working[i] = {
        ...currentStep,
        status: 'unknown',
        receipt: result.receipt,
        message: result.message || '結果未明 (unknown)，已保留原始請求封包供安全重試'
      };
      setSteps([...working]);
      setRunning(false);
      setRunOutcome({
        status: 'unknown',
        message: `步驟「${currentStep.label}」狀態未明 (unknown)。請點選「安全重試（先查詢 operation.get）」或「清除結果」。`
      });
      return;
    }

    setRunning(false);
    setRunOutcome({
      status: 'accepted',
      message: `已完成暫存與啟用發布：${sourceId.trim()} / ${workflowId.trim()} @ ${sourceRevision.trim()}`
    });
    onActivated?.({
      sourceId: sourceId.trim(),
      workflowId: workflowId.trim(),
      sourceRevision: sourceRevision.trim()
    });
  };

  const handleStartStageAndActivate = async () => {
    if (!verification.ready || hashVerifyError || !computedManifestHash) {
      return;
    }
    setRunning(true);
    setRunOutcome(null);

    try {
      const cleanSourceId = sourceId.trim();
      const cleanWorkflowId = workflowId.trim();
      const cleanRevision = sourceRevision.trim();
      const projectRef = {
        store_id: 'local',
        namespace: 'personal',
        project_id: projectId
      };

      const beginEnvelope = buildCommandEnvelope(
        projectId,
        'replica.begin',
        {
          source_id: cleanSourceId,
          workflow_id: cleanWorkflowId,
          source_revision: cleanRevision,
          manifest_hash: computedManifestHash,
          manifest: verification.candidateManifest
        },
        createOperationId('begin'),
        expectedRevision
      );

      const beginBytes = encodeUtf8(canonicalJson(beginEnvelope)).length;
      if (beginBytes > limits.maxRequestBytes) {
        throw new Error(
          `replica.begin 請求大小 (${beginBytes} bytes) 超過單次請求上限 (${limits.maxRequestBytes} bytes)`
        );
      }

      const allChunks = [];
      for (const entry of verification.matchedEntries) {
        if (!entry.localRecord) {
          throw new Error(`找不到檔案位元組：${entry.path}`);
        }
        const fileChunks = await splitBytesIntoChunks(
          entry.localRecord.path,
          entry.localRecord.bytes,
          limits.chunkSize
        );
        allChunks.push(...fileChunks);
      }

      const chunkEnvelopes = packChunkPutEnvelopes({
        projectRef,
        sourceId: cleanSourceId,
        workflowId: cleanWorkflowId,
        sourceRevision: cleanRevision,
        expectedRevision,
        chunkRecords: allChunks,
        limits
      });

      const activateEnvelope = buildCommandEnvelope(
        projectId,
        'replica.activate',
        {
          source_id: cleanSourceId,
          workflow_id: cleanWorkflowId,
          source_revision: cleanRevision,
          manifest_hash: computedManifestHash
        },
        createOperationId('activate'),
        expectedRevision
      );

      const builtSteps = [
        {
          label: '1. replica.begin（建立不可變暫存版本）',
          envelope: beginEnvelope,
          status: 'pending',
          receipt: null,
          message: '等待送出'
        },
        ...chunkEnvelopes.map((env, idx) => ({
          label: `2.${idx + 1}. replica.chunk.put（上傳 ${env.payload.chunks.length} 個區塊）`,
          envelope: env,
          status: 'pending',
          receipt: null,
          message: '等待送出'
        })),
        {
          label: '3. replica.activate（驗證完整檔案並原子切換發布）',
          envelope: activateEnvelope,
          status: 'pending',
          receipt: null,
          message: '等待送出'
        }
      ];

      setSteps(builtSteps);
      await runStepList(builtSteps, 0, false);
    } catch (err) {
      setRunning(false);
      setRunOutcome({
        status: 'rejected',
        message: `預檢或分塊準備失敗（未送出任何寫入）：${err.message}`
      });
    }
  };

  const handleRetryUncertain = async () => {
    if (running || steps.length === 0) return;
    const firstPendingIdx = steps.findIndex((s) => s.status !== 'accepted');
    if (firstPendingIdx === -1) return;
    await runStepList(steps, firstPendingIdx, true);
  };

  const handleCheckStepOperationOnly = async (index) => {
    const step = steps[index];
    if (!step || running) return;
    try {
      const checked = await getOperationStatus({
        projectId,
        operationId: step.envelope.operation_id,
        envelope: step.envelope
      });
      setSteps((prev) =>
        prev.map((s, idx) =>
          idx === index
            ? {
                ...s,
                status: checked.status === 'accepted' || checked.status === 'rejected' ? checked.status : 'unknown',
                receipt: checked.receipt,
                message: `operation.get 回傳 ${checked.status}`
              }
            : s
        )
      );
    } catch (err) {
      setSteps((prev) =>
        prev.map((s, idx) => (idx === index ? { ...s, message: `查詢 operation.get 失敗：${err.message}` } : s))
      );
    }
  };

  const handleClearRunState = () => {
    if (running) return;
    setSteps([]);
    setRunOutcome(null);
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '14px' }}>
      {!canPlan && (
        <div style={{ padding: '12px', background: '#fffbeb', border: '1px solid #f59e0b', borderRadius: '8px', color: '#92400e', fontSize: '13px' }}>
          目前權限僅限唯讀檢視（canPlan = false），無法執行暫存或發布寫入操作。
        </div>
      )}

      <div style={cardStyle}>
        <strong style={{ fontSize: '15px', color: '#0f172a', display: 'block', marginBottom: '6px' }}>
          本地 JSON + 檔案 Manifest 上傳（僅限本地，無外部連接器）
        </strong>
        <div style={{ fontSize: '12px', color: '#475569', marginBottom: '12px' }}>
          讀取瀏覽器選取之原始位元組（保留 UTF-8 與原始換行，不寫入本機檔案系統），驗證每個檔案的 SHA-256、大小與區塊數後，依序執行 begin → chunk.put → activate。
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(190px, 1fr))', gap: '10px', marginBottom: '12px' }}>
          <div>
            <label style={{ fontSize: '12px', color: '#334155', display: 'block', marginBottom: '2px' }}>source_id *</label>
            <input style={inputStyle} value={sourceId} onChange={(e) => setSourceId(e.target.value)} disabled={running || hasActiveRun} />
          </div>
          <div>
            <label style={{ fontSize: '12px', color: '#334155', display: 'block', marginBottom: '2px' }}>workflow_id *</label>
            <input style={inputStyle} value={workflowId} onChange={(e) => setWorkflowId(e.target.value)} disabled={running || hasActiveRun} />
          </div>
          <div>
            <label style={{ fontSize: '12px', color: '#334155', display: 'block', marginBottom: '2px' }}>source_revision *</label>
            <input
              style={inputStyle}
              value={sourceRevision}
              onChange={(e) => setSourceRevision(e.target.value)}
              placeholder="例如 logical-0001 或 commit SHA"
              disabled={running || hasActiveRun}
            />
          </div>
          <div>
            <label style={{ fontSize: '12px', color: '#334155', display: 'block', marginBottom: '2px' }}>expected_revision (CAS)</label>
            <input
              style={inputStyle}
              type="number"
              min={0}
              step={1}
              value={expectedRevision}
              onChange={(e) => setExpectedRevision(Number(e.target.value))}
              disabled={running || hasActiveRun}
            />
          </div>
          {!parsedExternalManifest && (
            <>
              <div>
                <label style={{ fontSize: '12px', color: '#334155', display: 'block', marginBottom: '2px' }}>workflow.title</label>
                <input style={inputStyle} value={workflowTitle} onChange={(e) => setWorkflowTitle(e.target.value)} disabled={running || hasActiveRun} />
              </div>
              <div>
                <label style={{ fontSize: '12px', color: '#334155', display: 'block', marginBottom: '2px' }}>workflow.status</label>
                <input style={inputStyle} value={workflowStatus} onChange={(e) => setWorkflowStatus(e.target.value)} disabled={running || hasActiveRun} />
              </div>
            </>
          )}
        </div>

        {/* Optional Manifest JSON input */}
        <div style={{ borderTop: '1px solid #e2e8f0', paddingTop: '12px', marginBottom: '12px' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '6px', flexWrap: 'wrap', gap: '8px' }}>
            <label style={{ fontSize: '13px', fontWeight: 600, color: '#0f172a' }}>
              步驟 1（選填）：載入或貼上現有 Manifest JSON（若留空則依所選本地檔案自動建立）
            </label>
            <label style={{ ...btnStyle, display: 'inline-block' }}>
              選擇 Manifest JSON 檔
              <input
                type="file"
                accept=".json,application/json"
                style={{ display: 'none' }}
                disabled={running || hasActiveRun}
                onChange={handleManifestFileUpload}
              />
            </label>
          </div>
          <textarea
            rows={5}
            style={{ ...inputStyle, fontFamily: 'monospace', fontSize: '12px' }}
            value={manifestJsonText}
            onChange={(e) => handleManifestJsonChange(e.target.value)}
            disabled={running || hasActiveRun}
            placeholder='可貼上 { "source": ..., "workflow": ..., "files": [...] } 或完整 replica.begin payload JSON'
          />
          {manifestParseError && <div style={{ fontSize: '12px', color: '#b91c1c', marginTop: '4px' }}>{manifestParseError}</div>}
        </div>

        {/* Local files picker */}
        <div style={{ borderTop: '1px solid #e2e8f0', paddingTop: '12px' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '8px', marginBottom: '8px' }}>
            <strong style={{ fontSize: '13px', color: '#0f172a' }}>步驟 2：選取本地檔案（原始位元組驗證）</strong>
            <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
              <label style={{ ...btnStyle, display: 'inline-block' }}>
                選取多個檔案
                <input
                  type="file"
                  multiple
                  style={{ display: 'none' }}
                  disabled={running || hasActiveRun}
                  onChange={(e) => {
                    handleLocalFilesSelected(e.target.files);
                    e.target.value = '';
                  }}
                />
              </label>
              <label style={{ ...btnStyle, display: 'inline-block' }}>
                選取整個資料夾
                <input
                  type="file"
                  multiple
                  webkitdirectory=""
                  directory=""
                  style={{ display: 'none' }}
                  disabled={running || hasActiveRun}
                  onChange={(e) => {
                    handleLocalFilesSelected(e.target.files);
                    e.target.value = '';
                  }}
                />
              </label>
              {localFiles.length > 0 && (
                <button
                  type="button"
                  style={btnStyle}
                  disabled={running || hasActiveRun}
                  onClick={() => setLocalFiles([])}
                >
                  清空已選檔案
                </button>
              )}
            </div>
          </div>

          {readingFiles && <div style={{ fontSize: '12px', color: '#0f766e' }}>正在讀取檔案原始位元組並計算 SHA-256...</div>}
          {fileReadError && <div style={{ fontSize: '12px', color: '#b91c1c' }}>{fileReadError}</div>}

          {localFiles.length > 0 && !parsedExternalManifest && (
            <div style={{ overflowX: 'auto', marginTop: '8px' }}>
              <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: '12px' }}>
                <thead>
                  <tr style={{ textAlign: 'left', borderBottom: '1px solid #cbd5e1' }}>
                    <th style={{ padding: '6px' }}>相對路徑（可調整）</th>
                    <th style={{ padding: '6px' }}>大小</th>
                    <th style={{ padding: '6px' }}>區塊數</th>
                    <th style={{ padding: '6px' }}>SHA-256</th>
                    <th style={{ padding: '6px' }}>移除</th>
                  </tr>
                </thead>
                <tbody>
                  {localFiles.map((lf) => (
                    <tr key={lf.id} style={{ borderBottom: '1px solid #f1f5f9' }}>
                      <td style={{ padding: '6px', minWidth: '200px' }}>
                        <input
                          style={inputStyle}
                          value={lf.path}
                          disabled={running || hasActiveRun}
                          onChange={(e) => updateLocalFilePath(lf.id, e.target.value)}
                        />
                      </td>
                      <td style={{ padding: '6px', whiteSpace: 'nowrap' }}>{formatByteSize(lf.size)} ({lf.size})</td>
                      <td style={{ padding: '6px' }}>{lf.chunkCount}</td>
                      <td style={{ padding: '6px', fontFamily: 'monospace', wordBreak: 'break-all' }}>{lf.sha256}</td>
                      <td style={{ padding: '6px' }}>
                        <button
                          type="button"
                          style={btnStyle}
                          disabled={running || hasActiveRun}
                          onClick={() => removeLocalFile(lf.id)}
                        >
                          移除
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      </div>

      {/* Pre-flight verification summary */}
      <div style={cardStyle}>
        <strong style={{ fontSize: '14px', color: '#0f172a', display: 'block', marginBottom: '8px' }}>
          步驟 3：本地完整性預檢（SHA-256 / 區塊數 / 大小上限）
        </strong>
        <div style={{ fontSize: '12px', color: '#334155', display: 'flex', flexWrap: 'wrap', gap: '16px', marginBottom: '8px' }}>
          <span>檔案數：{verification.matchedEntries.length} / {limits.maxFiles}</span>
          <span>
            總位元組：{formatByteSize(verification.manifestValidation.totalFileBytes)} / {formatByteSize(limits.maxVersionBytes)}
          </span>
          <span>
            Manifest JSON：{verification.manifestValidation.canonicalBytes} / {limits.maxManifestBytes} bytes
          </span>
          <span style={{ wordBreak: 'break-all' }}>計算 manifest_hash：{computedManifestHash || '—'}</span>
        </div>

        {parsedExternalManifest && verification.matchedEntries.length > 0 && (
          <div style={{ overflowX: 'auto', marginBottom: '10px' }}>
            <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: '12px' }}>
              <thead>
                <tr style={{ textAlign: 'left', borderBottom: '1px solid #cbd5e1' }}>
                  <th style={{ padding: '6px' }}>Manifest 路徑</th>
                  <th style={{ padding: '6px' }}>大小 (預期 / 實際)</th>
                  <th style={{ padding: '6px' }}>區塊數</th>
                  <th style={{ padding: '6px' }}>驗證狀態</th>
                </tr>
              </thead>
              <tbody>
                {verification.matchedEntries.map((entry, idx) => (
                  <tr key={`${entry.path}::${idx}`} style={{ borderBottom: '1px solid #f1f5f9' }}>
                    <td style={{ padding: '6px', wordBreak: 'break-all' }}>{entry.path}</td>
                    <td style={{ padding: '6px' }}>
                      {entry.expectedSize} / {entry.actualSize ?? '缺少'}
                    </td>
                    <td style={{ padding: '6px' }}>{entry.chunkCount}</td>
                    <td
                      style={{
                        padding: '6px',
                        color: entry.status === 'ok' ? '#065f46' : '#b91c1c',
                        fontWeight: 600
                      }}
                    >
                      {entry.detail}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {(verification.errors.length > 0 || hashVerifyError) && (
          <div style={{ padding: '10px', background: '#fef2f2', border: '1px solid #fecaca', borderRadius: '6px', color: '#991b1b', fontSize: '12px', marginBottom: '10px' }}>
            <strong>無法執行暫存／啟用，請先修正以下問題：</strong>
            <ul style={{ margin: '6px 0 0', paddingLeft: '18px' }}>
              {hashVerifyError && <li>{hashVerifyError}</li>}
              {verification.errors.map((err, i) => (
                <li key={i}>{err}</li>
              ))}
            </ul>
          </div>
        )}

        <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap', alignItems: 'center' }}>
          <button
            type="button"
            style={primaryBtnStyle}
            disabled={!verification.ready || Boolean(hashVerifyError) || !computedManifestHash || running || hasActiveRun}
            onClick={handleStartStageAndActivate}
          >
            {running ? '正在執行暫存與啟用...' : '開始安全暫存與啟用 (begin → chunk.put → activate)'}
          </button>
          {hasActiveRun && !running && steps.some((s) => s.status === 'unknown' || s.status === 'pending') && (
            <button type="button" style={primaryBtnStyle} onClick={handleRetryUncertain}>
              安全重試（先查詢 operation.get）
            </button>
          )}
          {hasActiveRun && !running && (
            <button type="button" style={btnStyle} onClick={handleClearRunState}>
              清除結果／重設狀態
            </button>
          )}
        </div>
      </div>

      {/* Execution progress & retained operation receipts */}
      {steps.length > 0 && (
        <div style={cardStyle}>
          <strong style={{ fontSize: '14px', color: '#0f172a', display: 'block', marginBottom: '8px' }}>
            執行步驟與 Operation 收據紀錄
          </strong>
          {runOutcome && (
            <div
              style={{
                padding: '10px',
                borderRadius: '6px',
                marginBottom: '10px',
                fontSize: '13px',
                background:
                  runOutcome.status === 'accepted'
                    ? '#ecfdf5'
                    : runOutcome.status === 'rejected'
                    ? '#fef2f2'
                    : '#fffbeb',
                color:
                  runOutcome.status === 'accepted'
                    ? '#065f46'
                    : runOutcome.status === 'rejected'
                    ? '#991b1b'
                    : '#92400e',
                border:
                  runOutcome.status === 'accepted'
                    ? '1px solid #a7f3d0'
                    : runOutcome.status === 'rejected'
                    ? '1px solid #fecaca'
                    : '1px solid #fcd34d'
              }}
            >
              {runOutcome.message}
            </div>
          )}

          <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
            {steps.map((step, idx) => (
              <div
                key={step.envelope.operation_id}
                style={{
                  border: '1px solid #e2e8f0',
                  borderRadius: '6px',
                  padding: '10px',
                  background: step.status === 'unknown' ? '#fffbeb' : '#f8fafc'
                }}
              >
                <div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: '8px', alignItems: 'center' }}>
                  <strong style={{ fontSize: '13px', color: '#0f172a' }}>{step.label}</strong>
                  <span style={{ fontSize: '12px', fontWeight: 700, color: '#334155' }}>狀態：{step.status}</span>
                </div>
                <div style={{ fontSize: '12px', color: '#475569', marginTop: '4px', wordBreak: 'break-all' }}>
                  operation_id: <code>{step.envelope.operation_id}</code> · expected_revision: {step.envelope.expected_revision}
                </div>
                <div style={{ fontSize: '12px', color: '#334155', marginTop: '4px' }}>{step.message}</div>
                <div style={{ display: 'flex', gap: '8px', marginTop: '6px', flexWrap: 'wrap' }}>
                  <button
                    type="button"
                    style={btnStyle}
                    disabled={running}
                    onClick={() => handleCheckStepOperationOnly(idx)}
                  >
                    查詢 operation.get
                  </button>
                  {step.receipt && (
                    <details>
                      <summary style={{ cursor: 'pointer', fontSize: '12px', color: '#334155' }}>檢視收據 JSON</summary>
                      <pre style={{ margin: '6px 0 0', fontSize: '11px', background: '#ffffff', padding: '8px', borderRadius: '4px', overflow: 'auto' }}>
                        {JSON.stringify(step.receipt, null, 2)}
                      </pre>
                    </details>
                  )}
                </div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
