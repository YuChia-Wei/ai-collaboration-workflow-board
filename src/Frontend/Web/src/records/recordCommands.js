import { HUMAN_CONTRACT_VERSION, MAX_COMMAND_BYTES_HUMAN, MAX_COMMAND_BYTES_LOCAL, MAX_OPERATION_ID_LEN, HUMAN_COMMANDS, LOCAL_COMMANDS, getWorkflowId, getWorkflowTasks } from "./recordModels.js";

export function utf8ByteLength(str) {
  const value = typeof str === 'string' ? str : '';
  if (typeof TextEncoder !== 'undefined') {
    return new TextEncoder().encode(value).length;
  }
  return unescape(encodeURIComponent(value)).length;
}

export function generateOperationId(prefix) {
  const safePrefix = String(prefix || 'op').replace(/[^a-zA-Z0-9_-]/g, '').slice(0, 24) || 'op';
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return `${safePrefix}-${crypto.randomUUID()}`.slice(0, MAX_OPERATION_ID_LEN);
  }
  const rand = Math.random().toString(36).slice(2, 10);
  return `${safePrefix}-${Date.now()}-${rand}`.slice(0, MAX_OPERATION_ID_LEN);
}

export async function computeSha256Hex(text) {
  if (
    typeof crypto === 'undefined' ||
    !crypto.subtle ||
    typeof crypto.subtle.digest !== 'function' ||
    typeof TextEncoder === 'undefined'
  ) {
    return { supported: false, hash: null };
  }
  try {
    const bytes = new TextEncoder().encode(typeof text === 'string' ? text : '');
    const digest = await crypto.subtle.digest('SHA-256', bytes);
    const arr = Array.from(new Uint8Array(digest));
    return {
      supported: true,
      hash: arr.map((b) => b.toString(16).padStart(2, '0')).join(''),
    };
  } catch {
    return { supported: false, hash: null };
  }
}

// Keep numeric evidence as entered when Number would round it or change its spelling.
export function parseRecordInput(text) {
  return JSON.parse(text, (_, value, context) => {
    if (typeof value !== 'number') return value;
    if (context?.source && JSON.rawJSON && context.source !== JSON.stringify(value)) {
      return JSON.rawJSON(context.source);
    }
    if (!Number.isFinite(value) || (Number.isInteger(value) && !Number.isSafeInteger(value))) {
      if (context?.source && JSON.rawJSON) return JSON.rawJSON(context.source);
      throw new Error('此瀏覽器無法精確儲存這個數值。');
    }
    return value;
  });
}

export function stableJsonStringify(val) {
  if (val === null || typeof val !== 'object' || JSON.isRawJSON?.(val)) {
    return JSON.stringify(val);
  }
  if (Array.isArray(val)) {
    return `[${val.map((item) => stableJsonStringify(item)).join(',')}]`;
  }
  const keys = Object.keys(val).sort((a, b) => {
    const left = Array.from(a, ch => ch.codePointAt(0));
    const right = Array.from(b, ch => ch.codePointAt(0));
    for (let i=0; i < Math.min(left.length,right.length); i++)
      if (left[i] !== right[i]) return left[i] - right[i];
    return left.length - right.length;
  });
  return `{${keys.map((k) => `${JSON.stringify(k)}:${stableJsonStringify(val[k])}`).join(',')}}`;
}

export async function validReceipt(receipt, envelope) {
  if (receipt?.accepted !== true || receipt.operation_id !== envelope.operation_id ||
      receipt.workflow_id !== envelope.workflow_id || receipt.revision !== envelope.expected_revision + 1) return false;
  const digest = await computeSha256Hex(stableJsonStringify(envelope));
  return digest.hash !== null && digest.hash === receipt.payload_hash;
}

function pendingStorageKey(productId, mode, namespace) {
  return `work_records_pending_v1:${String(productId || '')}:${String(mode || 'human')}:${namespace}`;
}

export function readPendingCommand(productId, mode, namespace) {
  if (typeof window === 'undefined' || !window.sessionStorage) return null;
  try {
    const raw = window.sessionStorage.getItem(pendingStorageKey(productId, mode, namespace));
    if (!raw) return null;
    const parsed = parseRecordInput(raw);
    if (!parsed || typeof parsed !== 'object' || !parsed.envelope) return null;
    return parsed;
  } catch {
    return null;
  }
}

export function writePendingCommand(productId, mode, namespace, record) {
  if (typeof window === 'undefined' || !window.sessionStorage) return;
  try {
    const safeRecord = {
      mode,
      productId,
      namespace: record.namespace || '',
      envelope: record.envelope,
      createdAt: record.createdAt || new Date().toISOString(),
      attempts: Number(record.attempts || 0),
      uncertain: Boolean(record.uncertain),
      lastStatus: record.lastStatus || null,
      lastError: record.lastError || '',
    };
    window.sessionStorage.setItem(pendingStorageKey(productId, mode, namespace), JSON.stringify(safeRecord));
  } catch {
    // Ignore storage quota / privacy mode failures while keeping in-memory state.
  }
}

export function clearPendingCommand(productId, mode, namespace) {
  if (typeof window === 'undefined' || !window.sessionStorage) return;
  try {
    window.sessionStorage.removeItem(pendingStorageKey(productId, mode, namespace));
  } catch {
    // Ignore storage access errors.
  }
}

export function getCommandTemplate(mode, commandType, wf) {
  const wfId = getWorkflowId(wf) || 'wf-example-01';
  const taskId = getWorkflowTasks(wf)[0]?.id || 'task-1';
  if (mode === 'local') {
    const localTemplates = {
      create_workflow: {
        title: '本機工作紀錄範例',
        goal: '驗證本機工作流命令與可攜匯出',
        authorized_scope: 'local-workspace',
        source: { repo: 'local', branch: 'main', commit: 'r1' },
        policy_version: '1',
        template_version: '1',
        next_step: '建立第一個工作步驟',
        next_owner: 'slice-implementer',
      },
      update_workflow: {
        next_step: wf?.next_step || '檢視最新工作項目',
        next_owner: wf?.next_owner || 'slice-implementer',
      },
      add_step: {
        id: 'step-1',
        title: '實作並執行驗證',
        owner_skill: 'slice-implementer',
        order: getWorkflowTasks(wf).length + 1,
      },
      update_step: {
        id: taskId,
        status: 'active',
      },
      approve: {
        document_id: Object.keys(wf?.documents || {})[0] || 'plan.md',
      },
      document: {
        id: 'plan.md',
        action: 'create',
        name: '實作計畫',
        content: '# 實作計畫\n\n- [x] 初始草案\n',
        required: true,
        final: false,
      },
      evidence: {
        id: 'ev-1',
        command: 'dotnet test',
        result: '全部測試通過',
        outcome: 'passed',
        environment: { os: 'local' },
        source_commit: '0000000',
      },
      log: {
        text: '已核對最新 revision 並完成本機紀錄更新。',
      },
      handoff: {
        next_step: '請下一個 session 接手驗證',
        next_owner: 'code-reviewer',
        blockers: [],
        failures: [],
        limitations: [],
      },
    };
    return localTemplates[commandType] || {};
  }

  const humanTemplates = {
    create_workflow: {
      title: '新人工工作紀錄',
      goal: '記錄需求核對、任務推進與交付證據',
      workflow_kind: 'feature',
      owner_skill: 'slice-implementer',
      authorized_scope: 'board-records',
      next_step: '新增第一張任務卡',
      next_owner: 'slice-implementer',
    },
    update_workflow: {
      title: wf?.title || '更新工作標題',
      goal: wf?.goal || '更新工作目標',
      workflow_kind: wf?.workflow_kind || 'feature',
      owner_skill: wf?.owner_skill || 'slice-implementer',
      authorized_scope: wf?.authorized_scope || 'board-records',
      next_step: wf?.next_step || '確認下一步任務',
      next_owner: wf?.next_owner || 'slice-implementer',
    },
    add_task: {
      id: 'task-1',
      title: '完成核心規格檢查',
      owner_skill: 'slice-implementer',
      dependencies: [],
    },
    transition: {
      task_id: taskId,
      status: 'completed',
      result_summary: '已完成檢核並確認無遺留問題',
      finding_status: 'no_findings',
      evidence_ids: [],
      workflow_status: 'in_progress',
      next_step: '接續下一項任務',
      next_owner: wf?.next_owner || 'slice-implementer',
    },
    document: {
      id: 'design-note.md',
      action: 'create',
      name: '設計說明',
      content: '# 設計說明\n\n- [ ] 待補齊細部驗證\n',
      required: false,
      final: false,
    },
    log: {
      text: '已檢視工作項目並更新進度紀錄。',
    },
    handoff: {
      next_step: '交由審閱者核對文件與證據',
      next_owner: 'code-reviewer',
      blockers: [],
      failures: [],
      limitations: [],
    },
    evidence: {
      id: 'ev-1',
      command: 'npm test',
      result: '測試全部通過',
      outcome: 'passed',
      environment: {},
    },
  };
  return humanTemplates[commandType] || { workflow_id: wfId };
}

export function buildEnvelope({ mode, namespace, workflowId, operationId, expectedRevision, type, payload, client, session }) {
  if (mode === 'local') {
    const env = {
      namespace: String(namespace || 'demo').trim() || 'demo',
      workflow_id: String(workflowId || '').trim(),
      operation_id: String(operationId || '').trim(),
      expected_revision: expectedRevision,
      type,
      payload,
    };
    const cleanClient = String(client || '').trim();
    const cleanSession = String(session || '').trim();
    if (cleanClient) env.client = cleanClient;
    if (cleanSession) env.session = cleanSession;
    return env;
  }
  const env = {
    service_contract_version: HUMAN_CONTRACT_VERSION,
    workflow_id: String(workflowId || '').trim(),
    operation_id: String(operationId || '').trim(),
    expected_revision: expectedRevision,
    type,
    payload,
  };
  const cleanNs = String(namespace || '').trim();
  if (cleanNs) {
    env.namespace = cleanNs;
  }
  return env;
}

export function validateEnvelopeClient(mode, envelope) {
  if (!envelope || typeof envelope !== 'object' || Array.isArray(envelope)) {
    return '命令封包必須為 JSON 物件。';
  }
  if (!envelope.workflow_id || typeof envelope.workflow_id !== 'string' || !envelope.workflow_id.trim()) {
    return '請提供非空的 workflow_id。';
  }
  if (
    !envelope.operation_id ||
    typeof envelope.operation_id !== 'string' ||
    !envelope.operation_id.trim() ||
    envelope.operation_id.length > MAX_OPERATION_ID_LEN
  ) {
    return `operation_id 必須為非空文字且不超過 ${MAX_OPERATION_ID_LEN} 字元。`;
  }
  if (
    typeof envelope.expected_revision !== 'number' ||
    !Number.isInteger(envelope.expected_revision) ||
    envelope.expected_revision < 0
  ) {
    return 'expected_revision 必須為非負整數。';
  }
  const allowed = mode === 'local' ? LOCAL_COMMANDS : HUMAN_COMMANDS;
  if (!allowed.includes(envelope.type)) {
    return `不支援的命令類型：${String(envelope.type || '')}。`;
  }
  if (!envelope.payload || typeof envelope.payload !== 'object' || Array.isArray(envelope.payload)) {
    return 'payload 必須為 JSON 物件。';
  }
  if (mode === 'local' && (!envelope.namespace || !String(envelope.namespace).trim())) {
    return '本機紀錄模式必須指定 namespace。';
  }
  const serialized = JSON.stringify(envelope);
  const bytes = utf8ByteLength(serialized);
  const limit = mode === 'local' ? MAX_COMMAND_BYTES_LOCAL : MAX_COMMAND_BYTES_HUMAN;
  if (bytes > limit) {
    return `命令 UTF-8 大小（${bytes} bytes）超過上限 ${limit} bytes。`;
  }
  return null;
}

export async function fetchJsonSafe(url, options) {
  let res;
  try {
    res = await fetch(url, options);
  } catch (err) {
    if (err && err.name === 'AbortError') {
      return { aborted: true, ok: false, uncertain: false, status: 0, data: null, errorText: '已取消' };
    }
    return {
      aborted: false,
      ok: false,
      uncertain: true,
      status: 0,
      data: null,
      errorText: err && err.message ? `網路連線失敗：${err.message}` : '網路連線中斷，伺服器狀態未確認',
    };
  }

  let text = '';
  try {
    text = await res.text();
  } catch {
    return {
      aborted: false,
      ok: false,
      uncertain: true,
      status: res.status,
      data: null,
      errorText: '讀取回應內容失敗，操作結果未確認',
    };
  }

  let parsed = null;
  let invalidJson = false;
  if (text.trim()) {
    try {
      parsed = JSON.parse(text);
    } catch {
      invalidJson = true;
    }
  }

  if (invalidJson) {
    return {
      aborted: false,
      ok: false,
      uncertain: true,
      status: res.status,
      data: null,
      rawText: text,
      errorText: `回應非有效 JSON（HTTP ${res.status}），操作結果未確認`,
    };
  }

  if (res.status >= 500) {
    const serverMsg =
      (parsed && (parsed.message || parsed.error || parsed.detail)) || `伺服器錯誤 (HTTP ${res.status})`;
    return {
      aborted: false,
      ok: false,
      uncertain: true,
      status: res.status,
      data: parsed,
      errorText: `${serverMsg}（HTTP ${res.status}，操作結果未確認）`,
    };
  }

  if (!res.ok) {
    const errCode = parsed && parsed.error ? String(parsed.error) : '';
    const errMsg = parsed && (parsed.message || parsed.detail) ? String(parsed.message || parsed.detail) : '';
    const isConflict = res.status === 409 || errCode === 'revision_conflict';
    return {
      aborted: false,
      ok: false,
      uncertain: false,
      conflict: isConflict,
      status: res.status,
      errorCode: errCode,
      data: parsed,
      errorText: [errCode, errMsg].filter(Boolean).join('：') || `請求失敗（HTTP ${res.status}）`,
    };
  }

  return {
    aborted: false,
    ok: true,
    uncertain: false,
    conflict: false,
    status: res.status,
    data: parsed,
    rawText: text,
    errorText: '',
  };
}

export function triggerFileDownload(filename, content, mimeType) {
  if (typeof window === 'undefined' || typeof Blob === 'undefined') return;
  const blob = new Blob([content], { type: mimeType || 'text/plain;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function parseLinesToNonEmptyArray(text) {
  return String(text || '')
    .split('\n')
    .map((s) => s.trim())
    .filter(Boolean);
}
