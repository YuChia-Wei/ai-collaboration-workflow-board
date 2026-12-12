export const CONTRACT_VERSION = 'workflow-board/source-replica/1';
export const SCHEMA_VERSION = '1.0';
export const STORE_ID = 'local';
export const NAMESPACE = 'personal';

export const COMMANDS_ENDPOINT = '/api/local/source-replica/commands';
export const QUERIES_ENDPOINT = '/api/local/source-replica/queries';

export const EMPTY_SHA256 = 'sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855';

export const DEFAULT_LIMITS = Object.freeze({
  maxRequestBytes: 300000,
  maxManifestBytes: 240000,
  chunkSize: 49152,
  maxChunkBatch: 32,
  maxChunkReadRefs: 32,
  maxFileBytes: 16777216,
  maxVersionBytes: 33554432,
  maxFiles: 1000,
  maxListPage: 50,
  maxManifestPage: 50,
  maxBoardPage: 50,
  minBatchReadBytes: 70000,
  maxBatchReadBytes: 300000,
  defaultBatchReadBytes: 200000
});

const ASCII_ID_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,159}$/;
const OCTAL_MODE_RE = /^[0-7]{6}$/;
const SHA256_RE = /^sha256:[0-9a-f]{64}$/;
const BASE64_RE = /^[A-Za-z0-9+/]*={0,2}$/;
const CONTROL_CHAR_RE = /[\x00-\x1f\x7f]/;

const utf8Encoder = new TextEncoder();

function pickPositiveInt(candidate, fallback) {
  return Number.isSafeInteger(candidate) && candidate > 0 ? candidate : fallback;
}

export function mergeLimits(serverLimits) {
  if (!serverLimits || typeof serverLimits !== 'object') {
    return { ...DEFAULT_LIMITS };
  }
  const max = (name, fallback) => pickPositiveInt(serverLimits[name], fallback);
  return {
    ...DEFAULT_LIMITS, maxRequestBytes:max('request_bytes', DEFAULT_LIMITS.maxRequestBytes),
    maxManifestBytes:max('manifest_bytes', DEFAULT_LIMITS.maxManifestBytes), chunkSize:max('chunk_bytes', DEFAULT_LIMITS.chunkSize),
    maxChunkBatch:max('chunks_per_command', DEFAULT_LIMITS.maxChunkBatch), maxFileBytes:max('file_bytes', DEFAULT_LIMITS.maxFileBytes),
    maxVersionBytes:max('version_bytes', DEFAULT_LIMITS.maxVersionBytes), maxFiles:max('files', DEFAULT_LIMITS.maxFiles),
    maxListPage:max('page', DEFAULT_LIMITS.maxListPage), maxManifestPage:max('page', DEFAULT_LIMITS.maxManifestPage),
    maxBoardPage:max('page', DEFAULT_LIMITS.maxBoardPage)
  };
}

export function encodeUtf8(text) {
  return utf8Encoder.encode(String(text));
}

export function decodeUtf8Strict(bytes) {
  const decoder = new TextDecoder('utf-8', { fatal: true });
  return decoder.decode(bytes);
}

function compareUtf16(a, b) {
  if (a < b) return -1;
  if (a > b) return 1;
  return 0;
}

export function canonicalJson(value) {
  if (value === null) {
    return 'null';
  }
  const type = typeof value;
  if (type === 'boolean') {
    return value ? 'true' : 'false';
  }
  if (type === 'number') {
    if (!Number.isFinite(value) || !Number.isSafeInteger(value)) {
      throw new Error(`canonicalJson 僅支援安全整數，收到不合法數值：${String(value)}`);
    }
    if (Object.is(value, -0)) throw new Error('來源副本不接受負零');
    return String(value);
  }
  if (type === 'string') {
    return JSON.stringify(value);
  }
  if (Array.isArray(value)) {
    const parts = [];
    for (let i = 0; i < value.length; i += 1) {
      if (value[i] === undefined) {
        throw new Error('canonicalJson 陣列不可包含 undefined');
      }
      parts.push(canonicalJson(value[i]));
    }
    return `[${parts.join(',')}]`;
  }
  if (type === 'object') {
    const keys = Object.keys(value)
      .filter((k) => value[k] !== undefined)
      .sort(compareUtf16);
    const parts = [];
    for (let i = 0; i < keys.length; i += 1) {
      const k = keys[i];
      parts.push(`${JSON.stringify(k)}:${canonicalJson(value[k])}`);
    }
    return `{${parts.join(',')}}`;
  }
  throw new Error(`canonicalJson 不支援的型別：${type}`);
}

export async function sha256Hex(bytes) {
  if (!globalThis.crypto?.subtle) {
    throw new Error('目前瀏覽器環境不支援 Web Crypto SHA-256');
  }
  const view = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const digestBuffer = await globalThis.crypto.subtle.digest('SHA-256', view);
  const digestBytes = new Uint8Array(digestBuffer);
  let hex = '';
  for (let i = 0; i < digestBytes.length; i += 1) {
    hex += digestBytes[i].toString(16).padStart(2, '0');
  }
  return `sha256:${hex}`;
}

export async function valueDigest(value) {
  const jsonText = canonicalJson(value);
  return sha256Hex(encodeUtf8(jsonText));
}

export function bytesToBase64(bytes) {
  const view = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  if (view.length === 0) {
    return '';
  }
  const sliceSize = 8192;
  let binary = '';
  for (let offset = 0; offset < view.length; offset += sliceSize) {
    const chunk = view.subarray(offset, offset + sliceSize);
    binary += String.fromCharCode.apply(null, chunk);
  }
  return btoa(binary);
}

export function base64ToBytes(base64) {
  if (typeof base64 !== 'string') {
    throw new Error('Base64 內容必須為字串');
  }
  if (base64.length === 0) {
    return new Uint8Array(0);
  }
  if (base64.length % 4 !== 0 || !BASE64_RE.test(base64)) {
    throw new Error('Base64 格式不合法或缺少正確補齊');
  }
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  if (bytesToBase64(bytes) !== base64) {
    throw new Error('Base64 非標準 canonical padded 格式');
  }
  return bytes;
}

export function validateAsciiId(value, label) {
  if (typeof value !== 'string' || !ASCII_ID_RE.test(value) || ['__proto__','constructor','prototype'].includes(value)) {
    return `${label} 須以英數開頭，只能包含英數、點、底線或連字號，最多 160 字元`;
  }
  return null;
}

export function validateRelativePath(filePath) {
  if (typeof filePath !== 'string' || filePath.length === 0) {
    return '檔案路徑不可為空';
  }
  if (CONTROL_CHAR_RE.test(filePath)) {
    return `路徑包含控制字元：${filePath}`;
  }
  if (filePath.includes('\\')) {
    return `路徑不可包含反斜線：${filePath}`;
  }
  if (filePath.includes(':')) {
    return `路徑不可包含冒號：${filePath}`;
  }
  if (filePath.startsWith('/') || filePath.endsWith('/')) {
    return `路徑必須為相對路徑且不可由 / 開頭或結尾：${filePath}`;
  }
  const segments = filePath.split('/');
  for (let i = 0; i < segments.length; i += 1) {
    const seg = segments[i];
    if (seg === '' || seg === '.' || seg === '..') {
      return `路徑包含空區段或 . / .. 區段：${filePath}`;
    }
  }
  return null;
}

export function validateMode(mode) {
  if (typeof mode !== 'string' || !OCTAL_MODE_RE.test(mode)) {
    return `mode 必須為 6 位八進位數字（例如 100644），收到：${String(mode)}`;
  }
  return null;
}

export function validateSha256(hash) {
  if (typeof hash !== 'string' || !SHA256_RE.test(hash)) {
    return `雜湊格式必須為 sha256:<64位小寫十六進位>，收到：${String(hash)}`;
  }
  return null;
}

export function validateManifest(manifest, expectedWorkflowId, limits = DEFAULT_LIMITS) {
  const errors = [];
  if (!manifest || typeof manifest !== 'object' || Array.isArray(manifest)) {
    return { valid: false, errors: ['Manifest 必須為 JSON 物件'], canonicalBytes: 0, totalFileBytes: 0 };
  }
  if (!manifest.source || typeof manifest.source !== 'object' || Array.isArray(manifest.source)) {
    errors.push('Manifest 缺少有效的 source 物件');
  }
  if (!manifest.workflow || typeof manifest.workflow !== 'object' || Array.isArray(manifest.workflow)) {
    errors.push('Manifest 缺少有效的 workflow 物件');
  } else {
    const wfIdErr = validateAsciiId(manifest.workflow.id, 'manifest.workflow.id');
    if (wfIdErr) {
      errors.push(wfIdErr);
    } else if (expectedWorkflowId && manifest.workflow.id !== expectedWorkflowId) {
      errors.push(`manifest.workflow.id (${manifest.workflow.id}) 必須等於 payload.workflow_id (${expectedWorkflowId})`);
    }
    if (typeof manifest.workflow.title !== 'string') {
      errors.push('manifest.workflow.title 必須為字串');
    }
    if (typeof manifest.workflow.status !== 'string') {
      errors.push('manifest.workflow.status 必須為字串');
    }
  }

  if (!Array.isArray(manifest.files)) {
    errors.push('Manifest 缺少 files 陣列');
  }

  let totalFileBytes = 0;
  const seenPaths = new Set();
  if (Array.isArray(manifest.files)) {
    if (manifest.files.length > limits.maxFiles) {
      errors.push(`檔案數量 (${manifest.files.length}) 超過上限 (${limits.maxFiles})`);
    }
    for (let i = 0; i < manifest.files.length; i += 1) {
      const entry = manifest.files[i];
      if (!entry || typeof entry !== 'object' || Array.isArray(entry)) {
        errors.push(`files[${i}] 必須為物件`);
        continue;
      }
      const pathErr = validateRelativePath(entry.path);
      if (pathErr) {
        errors.push(`files[${i}]: ${pathErr}`);
      } else if (seenPaths.has(entry.path)) {
        errors.push(`files[${i}]: 路徑重複 (${entry.path})`);
      } else {
        seenPaths.add(entry.path);
      }

      const modeErr = validateMode(entry.mode);
      if (modeErr) {
        errors.push(`files[${i}] (${entry.path || '?'}): ${modeErr}`);
      }

      if (!Number.isSafeInteger(entry.size) || entry.size < 0) {
        errors.push(`files[${i}] (${entry.path || '?'}): size 必須為非負安全整數`);
      } else {
        if (entry.size > limits.maxFileBytes) {
          errors.push(`files[${i}] (${entry.path || '?'}): 檔案大小 (${entry.size}) 超過單檔上限 (${limits.maxFileBytes})`);
        }
        totalFileBytes += entry.size;
      }

      const hashErr = validateSha256(entry.sha256);
      if (hashErr) {
        errors.push(`files[${i}] (${entry.path || '?'}): ${hashErr}`);
      } else if (entry.size === 0 && entry.sha256 !== EMPTY_SHA256) {
        errors.push(`files[${i}] (${entry.path || '?'}): 空檔案 SHA-256 必須為 ${EMPTY_SHA256}`);
      }
    }
  }

  if (totalFileBytes > limits.maxVersionBytes) {
    errors.push(`版本總位元組數 (${totalFileBytes}) 超過上限 (${limits.maxVersionBytes})`);
  }

  let canonicalBytes = 0;
  try {
    canonicalBytes = encodeUtf8(canonicalJson(manifest)).length;
    if (canonicalBytes > limits.maxManifestBytes) {
      errors.push(`Manifest canonical UTF-8 JSON (${canonicalBytes} bytes) 超過上限 (${limits.maxManifestBytes} bytes)`);
    }
  } catch (err) {
    errors.push(`Manifest 無法序列化為 canonical JSON：${err.message}`);
  }

  return {
    valid: errors.length === 0,
    errors,
    canonicalBytes,
    totalFileBytes
  };
}

export function createOperationId(prefix = 'op') {
  const cleanPrefix = String(prefix).replace(/[^A-Za-z0-9._-]/g, '-').slice(0, 24) || 'op';
  let randomPart;
  if (globalThis.crypto?.randomUUID) {
    randomPart = globalThis.crypto.randomUUID();
  } else {
    randomPart = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
  }
  return `${cleanPrefix}-${randomPart}`.slice(0, 160);
}

export async function splitBytesIntoChunks(path, bytes, chunkSize = DEFAULT_LIMITS.chunkSize) {
  const view = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  if (view.length === 0) {
    return [];
  }
  const chunks = [];
  let index = 0;
  for (let offset = 0; offset < view.length; offset += chunkSize) {
    const slice = view.subarray(offset, Math.min(offset + chunkSize, view.length));
    const chunkHash = await sha256Hex(slice);
    chunks.push({
      path,
      index,
      content_base64: bytesToBase64(slice),
      chunk_hash: chunkHash
    });
    index += 1;
  }
  return chunks;
}

export function packChunkPutEnvelopes({
  projectRef,
  sourceId,
  workflowId,
  sourceRevision,
  expectedRevision,
  chunkRecords,
  limits = DEFAULT_LIMITS
}) {
  if (!chunkRecords || chunkRecords.length === 0) {
    return [];
  }

  const makeEnvelope = (operationId, chunks) => ({
    service_contract_version: CONTRACT_VERSION,
    schema_version: SCHEMA_VERSION,
    project_ref: projectRef,
    command: 'replica.chunk.put',
    payload: {
      source_id: sourceId,
      workflow_id: workflowId,
      source_revision: sourceRevision,
      chunks
    },
    operation_id: operationId,
    expected_revision: expectedRevision
  });

  const batches = [];
  let currentOpId = createOperationId('chunk');
  let currentChunks = [];

  for (let i = 0; i < chunkRecords.length; i += 1) {
    const nextChunk = chunkRecords[i];
    const candidateChunks = [...currentChunks, nextChunk];
    const candidateEnvelope = makeEnvelope(currentOpId, candidateChunks);
    const candidateSize = encodeUtf8(canonicalJson(candidateEnvelope)).length;

    const exceedsBatch = candidateChunks.length > limits.maxChunkBatch;
    const exceedsBytes = candidateSize > limits.maxRequestBytes;

    if ((exceedsBatch || exceedsBytes) && currentChunks.length > 0) {
      batches.push(makeEnvelope(currentOpId, currentChunks));
      currentOpId = createOperationId('chunk');
      currentChunks = [nextChunk];
      const singleEnvelope = makeEnvelope(currentOpId, currentChunks);
      const singleSize = encodeUtf8(canonicalJson(singleEnvelope)).length;
      if (singleSize > limits.maxRequestBytes) {
        throw new Error(
          `單一區塊請求大小 (${singleSize} bytes) 超過上限 (${limits.maxRequestBytes} bytes)：${nextChunk.path}#${nextChunk.index}`
        );
      }
    } else if (exceedsBytes) {
      throw new Error(
        `單一區塊請求大小 (${candidateSize} bytes) 超過上限 (${limits.maxRequestBytes} bytes)：${nextChunk.path}#${nextChunk.index}`
      );
    } else {
      currentChunks = candidateChunks;
    }
  }

  if (currentChunks.length > 0) {
    batches.push(makeEnvelope(currentOpId, currentChunks));
  }
  return batches;
}

export function formatByteSize(bytes) {
  if (!Number.isFinite(bytes) || bytes < 0) {
    return '0 B';
  }
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(1)} KiB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
}
