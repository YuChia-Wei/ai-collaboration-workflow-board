import {
  CONTRACT_VERSION,
  SCHEMA_VERSION,
  STORE_ID,
  NAMESPACE,
  COMMANDS_ENDPOINT,
  QUERIES_ENDPOINT,
  DEFAULT_LIMITS,
  EMPTY_SHA256,
  base64ToBytes,
  canonicalJson,
  encodeUtf8,
  sha256Hex,
  valueDigest
} from './sourceReplicaProtocol.js';

export class SourceReplicaClientError extends Error {
  constructor(message, { code = 'client_error', status = null, uncertain = false, receipt = null, details = null } = {}) {
    super(message);
    this.name = 'SourceReplicaClientError';
    this.code = code;
    this.status = status;
    this.uncertain = uncertain;
    this.receipt = receipt;
    this.details = details;
  }
}

export function buildProjectRef(projectId) {
  if (typeof projectId !== 'string' || projectId.trim().length === 0) {
    throw new SourceReplicaClientError('缺少有效的 product.id，無法建立專案參照', { code: 'missing_project_id' });
  }
  return {
    store_id: STORE_ID,
    namespace: NAMESPACE,
    project_id: projectId
  };
}

export function buildQueryEnvelope(projectId, query, payload = {}) {
  return {
    service_contract_version: CONTRACT_VERSION,
    schema_version: SCHEMA_VERSION,
    project_ref: buildProjectRef(projectId),
    query,
    payload
  };
}

export function buildCommandEnvelope(projectId, command, payload, operationId, expectedRevision) {
  return {
    service_contract_version: CONTRACT_VERSION,
    schema_version: SCHEMA_VERSION,
    project_ref: buildProjectRef(projectId),
    command,
    payload,
    operation_id: operationId,
    expected_revision: expectedRevision
  };
}

export function assertSameProjectRef(response, expectedProjectRef) {
  const ref = response?.project_ref;
  if (!ref || typeof ref !== 'object' ||
    ref.store_id !== expectedProjectRef.store_id ||
    ref.namespace !== expectedProjectRef.namespace ||
    ref.project_id !== expectedProjectRef.project_id
  ) {
    throw new SourceReplicaClientError(
      `回應 project_ref 不符：預期 ${expectedProjectRef.store_id}/${expectedProjectRef.namespace}/${expectedProjectRef.project_id}，收到 ${ref?.store_id}/${ref?.namespace}/${ref?.project_id}`,
      { code: 'project_ref_mismatch' }
    );
  }
}

export function assertSameReplicaRef(response, { sourceId, workflowId, sourceRevision }) {
  if (response?.source_id !== sourceId) {
    throw new SourceReplicaClientError(
      `回應 source_id 不符：預期 ${sourceId}，收到 ${response?.source_id}`,
      { code: 'replica_ref_mismatch' }
    );
  }
  if (response?.workflow_id !== workflowId) {
    throw new SourceReplicaClientError(
      `回應 workflow_id 不符：預期 ${workflowId}，收到 ${response?.workflow_id}`,
      { code: 'replica_ref_mismatch' }
    );
  }
  if (response?.source_revision !== sourceRevision) {
    throw new SourceReplicaClientError(
      `回應 source_revision 不符：預期 ${sourceRevision}，收到 ${response?.source_revision}`,
      { code: 'replica_ref_mismatch' }
    );
  }
}

async function postEnvelope(endpoint, envelope, signal) {
  let response;
  let rawText = '';
  try {
    response = await fetch(endpoint, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'application/json'
      },
      body: canonicalJson(envelope),
      signal
    });
    rawText = await response.text();
  } catch (err) {
    if (err?.name === 'AbortError') {
      throw err;
    }
    throw new SourceReplicaClientError(
      `連線失敗或無法確認結果：${err?.message || '網路錯誤'}`,
      { code: 'network_uncertain', uncertain: true }
    );
  }

  let parsed = null;
  if (rawText.trim().length > 0) {
    try {
      parsed = JSON.parse(rawText);
    } catch {
      throw new SourceReplicaClientError(
        `伺服器回傳非 JSON 回應 (HTTP ${response.status})`,
        { code: 'invalid_json_response', status: response.status, uncertain: true }
      );
    }
  }

  if (!response.ok) {
    if (parsed?.accepted === false && response.status === 409) return parsed;
    const known = typeof parsed?.error === 'string' && [400,403,404,409,413].includes(response.status);
    throw new SourceReplicaClientError(known ? parsed.error : '來源副本回應無法確認', {
      code: known ? parsed.error : 'invalid_response', status: response.status, uncertain: !known
    });
  }
  return parsed;
}

function verify(condition) {
  if (!condition) throw new SourceReplicaClientError('回應與請求的版本、範圍或欄位不符', { code: 'invalid_response', uncertain: true });
}
const hash = value => typeof value === 'string' && /^sha256:[0-9a-f]{64}$/.test(value);
const nonnegative = value => Number.isSafeInteger(value) && value >= 0;
function checkReceipt(receipt, envelope) {
  assertSameProjectRef(receipt, envelope.project_ref);
  verify(receipt.operation_id === envelope.operation_id && hash(receipt.request_digest) &&
    typeof receipt.accepted === 'boolean' && nonnegative(receipt.expected_revision) && nonnegative(receipt.revision) &&
    (receipt.accepted ? receipt.error === null && receipt.revision === receipt.expected_revision + (receipt.command === 'replica.activate' ? 1 : 0)
      : typeof receipt.error === 'string'));
  if (envelope.command) {
    verify(receipt.command === envelope.command && receipt.expected_revision === envelope.expected_revision);
    assertSameReplicaRef(receipt, {sourceId: envelope.payload.source_id, workflowId: envelope.payload.workflow_id, sourceRevision: envelope.payload.source_revision});
  }
}

async function checkOriginalCommand(receipt, envelope, signal) {
  checkReceipt(receipt, envelope);
  const access = await fetch('/api/local/access', {signal});
  verify(access.ok);
  const {owner, actorRef} = await access.json();
  verify(typeof owner === 'string' && actorRef?.binding_id && actorRef?.subject_id && actorRef?.kind);
  const expected = await valueDigest({purpose: CONTRACT_VERSION, authority: {owner_id:owner, actor:actorRef}, command: envelope});
  verify(receipt.request_digest === expected);
}

export async function postQuery({ projectId, query, payload = {}, signal }) {
  const envelope = buildQueryEnvelope(projectId, query, payload);
  const result = await postEnvelope(QUERIES_ENDPOINT, envelope, signal);
  assertSameProjectRef(result, envelope.project_ref);
  if (query === 'replica.capabilities') {
    verify(result.service_contract_version === CONTRACT_VERSION && result.authority === 'source' && result.replica_read_only === true &&
      Array.isArray(result.commands) && Array.isArray(result.queries) && result.limits?.chunk_bytes === DEFAULT_LIMITS.chunkSize);
  } else if (query === 'replica.operation.get') {
    verify(result.operation_id === payload.operation_id && ['unknown','accepted','rejected'].includes(result.outcome));
    if (result.outcome !== 'unknown') {
      checkReceipt(result.receipt, {project_ref: envelope.project_ref, operation_id: payload.operation_id});
      verify(result.receipt.accepted === (result.outcome === 'accepted'));
    } else verify(!('receipt' in result));
  } else if (query === 'replica.list') {
    verify(Array.isArray(result.items) && result.items.length <= payload.limit &&
      result.items.every(i => i.complete === true && i.workflow?.id === i.workflow_id && hash(i.manifest_hash)) &&
      typeof result.has_more === 'boolean' && (result.has_more ? result.items.length > 0 && typeof result.cursor === 'string' : result.cursor === null));
  } else {
    assertSameReplicaRef(result, {sourceId:payload.source_id, workflowId:payload.workflow_id, sourceRevision:payload.source_revision});
    verify(result.complete === true && hash(result.manifest_hash) && Number.isSafeInteger(result.revision) && result.revision > 0);
    if (query === 'replica.read') {
      verify(result.metadata?.workflow?.id === payload.workflow_id && result.metadata?.source && !('files' in result.metadata) &&
        nonnegative(result.file_count) && nonnegative(result.total_bytes));
    }
    if (query === 'replica.manifest' || query === 'replica.board') {
      const entries = query === 'replica.manifest' ? result.files : result.tasks;
      verify(result.offset === payload.offset && nonnegative(result.total) && Array.isArray(entries) && entries.length <= payload.limit &&
        result.has_more === (payload.offset + entries.length < result.total) && (!result.has_more || entries.length > 0));
      if (query === 'replica.board') verify(result.projection_version === 'source-board/1' && nonnegative(result.issue_count) &&
        result.projection_complete === (result.issue_count === 0) && Array.isArray(result.issues) && result.issues.length <= result.issue_count);
    }
    if (query === 'replica.chunks.read') {
      verify(Array.isArray(result.chunks) && result.chunks.length > 0 && Array.isArray(result.remaining) && result.has_more === (result.remaining.length > 0));
      const refs = [...result.chunks, ...result.remaining];
      verify(refs.length === payload.refs.length && refs.every((r, index) => r.path === payload.refs[index].path && r.index === payload.refs[index].index));
    }
    if (query === 'replica.file.chunk') verify(result.path === payload.path && result.index === payload.index);
  }
  return result;
}

export async function getOperationStatus({ projectId, operationId, envelope, signal }) {
  const result = await postQuery({ projectId, query: 'replica.operation.get', payload: {operation_id: operationId}, signal });
  if (result.receipt && envelope) await checkOriginalCommand(result.receipt, envelope, signal);
  return {operation_id: result.operation_id, status: result.outcome, receipt: result.receipt ?? null, raw: result};
}

export async function executeCommandWithReconciliation({projectId, envelope, checkOperationFirst = false, signal}) {
  async function lookup() {
    const saved = await getOperationStatus({projectId, operationId: envelope.operation_id, envelope, signal});
    return {outcome: saved.status, receipt: saved.receipt, message: saved.receipt?.error, reconciledViaOperationGet: true};
  }
  try {
    if (checkOperationFirst) {
      const previous = await lookup();
      if (previous.outcome !== 'unknown') return previous;
    }
    verify(encodeUtf8(canonicalJson(envelope)).length <= DEFAULT_LIMITS.maxRequestBytes);
    const receipt = await postEnvelope(COMMANDS_ENDPOINT, envelope, signal);
    await checkOriginalCommand(receipt, envelope, signal);
    return {outcome: receipt.accepted ? 'accepted' : 'rejected', receipt, message: receipt.error, reconciledViaOperationGet: false};
  } catch (error) {
    if (error.name === 'AbortError') throw error;
    if (error.status && !error.uncertain) return {outcome:'rejected', receipt:null, message:error.message};
    try { return await lookup(); }
    catch (failure) {
      if (failure.name === 'AbortError') throw failure;
      return {outcome:'unknown', receipt:null, message:failure.message};
    }
  }
}

export async function verifyReconstructedManifest({ readResult, manifestFiles }) {
  const expectedHash = readResult?.manifest_hash;
  const expectedCount = readResult?.file_count;
  if (Number.isSafeInteger(expectedCount) && manifestFiles.length !== expectedCount) {
    return {
      verified: false,
      reason: `檔案總數不符：預期 ${expectedCount}，實際取得 ${manifestFiles.length}`,
      actualHash: null,
      expectedHash
    };
  }

  const baseManifest = readResult?.metadata;
  if (!baseManifest?.source || !baseManifest.workflow || !Number.isSafeInteger(expectedCount) ||
      manifestFiles.some(file => !nonnegative(file.size)) || manifestFiles.reduce((n,f) => n + f.size, 0) !== readResult.total_bytes) {
    return {
      verified: false,
      reason: 'replica.read 缺少完整 source / workflow 中繼資料，無法重建 Manifest 雜湊',
      actualHash: null,
      expectedHash
    };
  }

  const reconstructed = {
    ...baseManifest,
    files: manifestFiles
  };
  const actualHash = await valueDigest(reconstructed);
  if (expectedHash && actualHash !== expectedHash) {
    return {
      verified: false,
      reason: `重建 Manifest 雜湊不符：預期 ${expectedHash}，實際 ${actualHash}`,
      actualHash,
      expectedHash
    };
  }
  return {
    verified: Boolean(expectedHash),
    reason: expectedHash ? '重建 Manifest 雜湊與檔案數皆驗證通過' : '已計算重建 Manifest 雜湊（回應未提供 manifest_hash）',
    actualHash,
    expectedHash: expectedHash || actualHash
  };
}

export async function fetchAndVerifyFile({
  projectId,
  sourceId,
  workflowId,
  sourceRevision,
  fileRecord,
  manifestHash,
  limits = DEFAULT_LIMITS,
  onProgress,
  signal
}) {
  if (!fileRecord || typeof fileRecord.path !== 'string') {
    throw new SourceReplicaClientError('缺少有效的 manifest 檔案記錄');
  }
  if (!Number.isSafeInteger(fileRecord.size) || fileRecord.size < 0) {
    throw new SourceReplicaClientError(`檔案大小不合法：${fileRecord.path}`);
  }
  if (typeof fileRecord.sha256 !== 'string' || !fileRecord.sha256.startsWith('sha256:')) {
    throw new SourceReplicaClientError(`檔案缺少有效 SHA-256：${fileRecord.path}`);
  }

  if (fileRecord.size === 0) {
    const emptyBytes = new Uint8Array(0);
    const actualHash = await sha256Hex(emptyBytes);
    if (actualHash !== fileRecord.sha256 || actualHash !== EMPTY_SHA256) {
      throw new SourceReplicaClientError(
        `空檔案 SHA-256 驗證失敗：預期 ${fileRecord.sha256}，實際 ${actualHash}`,
        { code: 'hash_mismatch' }
      );
    }
    onProgress?.({ receivedChunks: 0, totalChunks: 0, receivedBytes: 0, totalBytes: 0 });
    return {
      bytes: emptyBytes,
      sha256: actualHash,
      chunkCount: 0
    };
  }

  const chunkSize = limits.chunkSize;
  const totalChunks = Math.ceil(fileRecord.size / chunkSize);
  const maxRefs = Math.min(limits.maxChunkReadRefs || 32, 32);
  const maxResponseBytes = Math.min(
    limits.maxBatchReadBytes || 300000,
    Math.max(limits.minBatchReadBytes || 70000, limits.defaultBatchReadBytes || 200000)
  );

  let pendingRefs = [];
  for (let index = 0; index < totalChunks; index += 1) {
    pendingRefs.push({ path: fileRecord.path, index });
  }

  const chunksByIndex = new Array(totalChunks);
  const seenIndices = new Set();
  let receivedBytes = 0;
  let guard = 0;

  while (pendingRefs.length > 0) {
    guard += 1;
    if (guard > totalChunks + 64) {
      throw new SourceReplicaClientError('讀取檔案區塊超過安全迴圈上限，已中止');
    }

    const batchRefs = pendingRefs.slice(0, maxRefs);
    const tailRefs = pendingRefs.slice(batchRefs.length);

    const res = await postQuery({
      projectId,
      query: 'replica.chunks.read',
      payload: {
        source_id: sourceId,
        workflow_id: workflowId,
        source_revision: sourceRevision,
        refs: batchRefs,
        max_response_bytes: maxResponseBytes
      },
      signal
    });
    assertSameReplicaRef(res, { sourceId, workflowId, sourceRevision });

    verify(res.manifest_hash === manifestHash);
    const returnedChunks = Array.isArray(res.chunks) ? res.chunks : [];
    const batchIndicesBefore = new Set(batchRefs.map((r) => r.index));
    let acceptedInCall = 0;

    for (let i = 0; i < returnedChunks.length; i += 1) {
      const chunk = returnedChunks[i];
      if (chunk.path !== fileRecord.path) {
        throw new SourceReplicaClientError(
          `區塊路徑不符：預期 ${fileRecord.path}，收到 ${chunk.path}`,
          { code: 'chunk_path_mismatch' }
        );
      }
      if (!Number.isSafeInteger(chunk.index) || chunk.index < 0 || chunk.index >= totalChunks) {
        throw new SourceReplicaClientError(
          `區塊索引超出範圍：${chunk.index}（總區塊數 ${totalChunks}）`,
          { code: 'chunk_index_invalid' }
        );
      }
      if (!batchIndicesBefore.has(chunk.index)) {
        throw new SourceReplicaClientError(
          `收到未請求的區塊索引：${chunk.index}`,
          { code: 'unexpected_chunk_index' }
        );
      }
      if (seenIndices.has(chunk.index)) {
        throw new SourceReplicaClientError(
          `收到重複區塊索引：${chunk.index}`,
          { code: 'duplicate_chunk_index' }
        );
      }

      const rawBytes = base64ToBytes(chunk.content_base64);
      const expectedChunkSize =
        chunk.index === totalChunks - 1
          ? fileRecord.size - chunk.index * chunkSize
          : chunkSize;
      if (rawBytes.length !== expectedChunkSize) {
        throw new SourceReplicaClientError(
          `區塊 #${chunk.index} 長度不符：預期 ${expectedChunkSize} bytes，實際 ${rawBytes.length} bytes`,
          { code: 'chunk_size_mismatch' }
        );
      }

      const actualChunkHash = await sha256Hex(rawBytes);
      if (actualChunkHash !== chunk.chunk_hash) {
        throw new SourceReplicaClientError(
          `區塊 #${chunk.index} SHA-256 驗證失敗：預期 ${chunk.chunk_hash}，實際 ${actualChunkHash}`,
          { code: 'chunk_hash_mismatch' }
        );
      }

      chunksByIndex[chunk.index] = rawBytes;
      seenIndices.add(chunk.index);
      receivedBytes += rawBytes.length;
      acceptedInCall += 1;
    }

    onProgress?.({
      receivedChunks: seenIndices.size,
      totalChunks,
      receivedBytes,
      totalBytes: fileRecord.size
    });

    const serverRemaining = Array.isArray(res.remaining)
      ? res.remaining.filter((r) => r && r.path === fileRecord.path && !seenIndices.has(r.index))
      : batchRefs.filter((r) => !seenIndices.has(r.index));

    if (acceptedInCall === 0 && serverRemaining.length >= batchRefs.length) {
      throw new SourceReplicaClientError('伺服器未回傳任何新區塊，無法完成下載', { code: 'stalled_chunk_read' });
    }

    const mergedMap = new Map();
    for (const r of serverRemaining) {
      mergedMap.set(r.index, { path: fileRecord.path, index: r.index });
    }
    for (const r of tailRefs) {
      if (!seenIndices.has(r.index)) {
        mergedMap.set(r.index, r);
      }
    }
    pendingRefs = Array.from(mergedMap.values()).sort((a, b) => a.index - b.index);
  }

  if (seenIndices.size !== totalChunks) {
    throw new SourceReplicaClientError(
      `區塊數量不足：預期 ${totalChunks}，實際收到 ${seenIndices.size}`,
      { code: 'incomplete_chunks' }
    );
  }

  const assembled = new Uint8Array(fileRecord.size);
  let writeOffset = 0;
  for (let i = 0; i < totalChunks; i += 1) {
    const part = chunksByIndex[i];
    assembled.set(part, writeOffset);
    writeOffset += part.length;
  }

  if (writeOffset !== fileRecord.size) {
    throw new SourceReplicaClientError(
      `重組後檔案大小不符：預期 ${fileRecord.size} bytes，實際 ${writeOffset} bytes`,
      { code: 'file_size_mismatch' }
    );
  }

  const actualFileHash = await sha256Hex(assembled);
  if (actualFileHash !== fileRecord.sha256) {
    throw new SourceReplicaClientError(
      `檔案 SHA-256 驗證失敗：預期 ${fileRecord.sha256}，實際 ${actualFileHash}`,
      { code: 'file_hash_mismatch' }
    );
  }

  return {
    bytes: assembled,
    sha256: actualFileHash,
    chunkCount: totalChunks
  };
}
