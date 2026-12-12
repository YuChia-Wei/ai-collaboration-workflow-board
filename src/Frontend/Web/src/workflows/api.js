export const COLLABORATION_CONTRACT_VERSION = 'workflow-board/collaboration/2';
export const COLLABORATION_SCHEMA_VERSION = '2.0';
export const REVIEW_DRAFT_SCHEMA = 'workflow-board/review-draft/1';

export const TERMINAL_WORKFLOW_STATUSES = new Set([
  'completed', 'cancelled'
]);

export const TASK_BOARD_COLUMNS = [
  { key: 'pending', label: '待處理 (pending)' },
  { key: 'in_progress', label: '進行中 (in_progress)' },
  { key: 'blocked', label: '受阻 (blocked)' },
  { key: 'completed', label: '已完成 (completed)' }
];

export const styles = {
  container: {
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Noto Sans TC', sans-serif",
    color: '#0f172a',
    lineHeight: 1.5,
    maxWidth: '1280px',
    margin: '0 auto',
    padding: '16px'
  },
  card: {
    backgroundColor: '#ffffff',
    border: '1px solid #cbd5e1',
    borderRadius: '8px',
    padding: '14px',
    marginBottom: '12px',
    boxShadow: '0 1px 2px rgba(15, 23, 42, 0.04)'
  },
  subCard: {
    backgroundColor: '#f8fafc',
    border: '1px solid #e2e8f0',
    borderRadius: '6px',
    padding: '10px',
    marginBottom: '8px'
  },
  headerRow: {
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    justifyContent: 'space-between',
    gap: '10px',
    marginBottom: '12px'
  },
  button: {
    padding: '6px 12px',
    borderRadius: '6px',
    border: '1px solid #cbd5e1',
    backgroundColor: '#ffffff',
    color: '#0f172a',
    cursor: 'pointer',
    fontSize: '13px',
    fontWeight: 500
  },
  primaryButton: {
    padding: '6px 12px',
    borderRadius: '6px',
    border: '1px solid #1d4ed8',
    backgroundColor: '#2563eb',
    color: '#ffffff',
    cursor: 'pointer',
    fontSize: '13px',
    fontWeight: 500
  },
  dangerButton: {
    padding: '6px 12px',
    borderRadius: '6px',
    border: '1px solid #b91c1c',
    backgroundColor: '#dc2626',
    color: '#ffffff',
    cursor: 'pointer',
    fontSize: '13px',
    fontWeight: 500
  },
  disabledButton: {
    padding: '6px 12px',
    borderRadius: '6px',
    border: '1px solid #e2e8f0',
    backgroundColor: '#f1f5f9',
    color: '#94a3b8',
    cursor: 'not-allowed',
    fontSize: '13px',
    fontWeight: 500
  },
  badge: {
    display: 'inline-block',
    padding: '2px 8px',
    borderRadius: '999px',
    fontSize: '12px',
    fontWeight: 600,
    backgroundColor: '#e2e8f0',
    color: '#334155'
  },
  infoBanner: {
    backgroundColor: '#eff6ff',
    border: '1px solid #93c5fd',
    color: '#1e3a8a',
    borderRadius: '8px',
    padding: '12px',
    marginBottom: '12px'
  },
  warnBanner: {
    backgroundColor: '#fffbeb',
    border: '1px solid #fcd34d',
    color: '#92400e',
    borderRadius: '8px',
    padding: '12px',
    marginBottom: '12px'
  },
  errorBanner: {
    backgroundColor: '#fef2f2',
    border: '1px solid #fca5a5',
    color: '#991b1b',
    borderRadius: '8px',
    padding: '12px',
    marginBottom: '12px'
  },
  successBanner: {
    backgroundColor: '#f0fdf4',
    border: '1px solid #86efac',
    color: '#166534',
    borderRadius: '8px',
    padding: '12px',
    marginBottom: '12px'
  },
  input: {
    width: '100%',
    boxSizing: 'border-box',
    padding: '7px 10px',
    borderRadius: '6px',
    border: '1px solid #cbd5e1',
    fontSize: '13px'
  },
  mono: {
    fontFamily: "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace",
    fontSize: '12px'
  }
};

export function getProductId(product) {
  if (!product) return '';
  if (typeof product === 'string') return product;
  return String(product.id ?? product.product_id ?? product.productId ?? '');
}

export function getProductName(product) {
  if (!product) return '';
  if (typeof product === 'string') return product;
  return String(product.name ?? product.title ?? getProductId(product));
}

export function buildWorkflowRef(workflowOrId, productId) {
  const existing =
    workflowOrId && typeof workflowOrId === 'object'
      ? workflowOrId.workflow_ref ?? workflowOrId.workflowRef ?? null
      : null;
  const wfId =
    typeof workflowOrId === 'string'
      ? workflowOrId
      : String(
          existing?.workflow_id ??
            workflowOrId?.workflow_id ??
            workflowOrId?.id ??
            ''
        );
  return {
    store_id: existing?.store_id ?? 'local',
    namespace: existing?.namespace ?? 'personal',
    record_kind: existing?.record_kind ?? 'collaboration',
    workflow_id: wfId,
    project_id: existing?.project_id ?? String(productId ?? '')
  };
}

export function workflowRefKey(refOrWorkflow, fallbackProductId = '') {
  const ref =
    refOrWorkflow && refOrWorkflow.workflow_id
      ? refOrWorkflow
      : buildWorkflowRef(refOrWorkflow, fallbackProductId);
  return [
    ref.store_id ?? 'local',
    ref.namespace ?? 'personal',
    ref.record_kind ?? 'collaboration',
    ref.workflow_id ?? '',
    ref.project_id ?? ''
  ].join('|');
}

export function isWorkflowTerminal(workflow) {
  const status = String(workflow?.status ?? '').trim().toLowerCase();
  return TERMINAL_WORKFLOW_STATUSES.has(status);
}

export function isWorkflowActive(workflow) {
  if (!workflow) return false;
  return workflow.status === 'active';
}

export function statusLabel(status) {
  const key = String(status ?? '').trim().toLowerCase();
  const map = {
    draft: '草稿 (draft)',
    planned: '已規劃 (planned)',
    ready: '就緒 (ready)',
    active: '執行中 (active)',
    running: '執行中 (running)',
    in_progress: '進行中 (in_progress)',
    paused: '暫停 (paused)',
    blocked: '受阻 (blocked)',
    pending: '待處理 (pending)',
    completed: '已完成 (completed)',
    done: '已完成 (done)',
    cancelled: '已取消 (cancelled)',
    canceled: '已取消 (canceled)',
    archived: '已封存 (archived)',
    deferred: '延後 (deferred)',
    open: '開啟 (open)',
    closed: '關閉 (closed)'
  };
  return map[key] || (status ? String(status) : '未知');
}

export function coverageLabel(coverage) {
  const key = String(coverage ?? 'unknown').trim().toLowerCase();
  const map = {
    unknown: 'unknown（未載入或未知）',
    complete: 'complete（完整觀察）',
    partial: 'partial（部分觀察）',
    stale: 'stale（沿用過期觀察）'
  };
  return map[key] || String(coverage);
}

export function formatDateTime(value) {
  if (!value) return '無資料';
  const d = new Date(value);
  if (Number.isNaN(d.getTime())) return String(value);
  return d.toLocaleString('zh-TW', { hour12: false });
}

export function extractNativeId(item) {
  if (!item) return '';
  return String(item.item_id ?? item.id ?? '');
}

export function extractNativeVersion(item) {
  if (!item) return '';
  const v = item.source_version ?? item.sourceVersion;
  return v == null ? '' : String(v);
}

export function isExternalPbi(pbi) {
  if (!pbi || typeof pbi !== 'object') return false;
  if (pbi.source === 'native') return false;
  if (pbi.source === 'external') return true;
  return pbi.repository_id != null && pbi.issue_id != null;
}

export function pbiSelectionKey(pbi) {
  if (!pbi) return '';
  if (isExternalPbi(pbi)) {
    return JSON.stringify([pbi.repository_id,pbi.issue_id]);
  }
  return `nat:${extractNativeId(pbi)}`;
}

export function pbiMatchesItem(pbi, item) {
  if (!pbi || !item) return false;
  const itemIsExt = isExternalPbi(item);
  const pbiIsExt = isExternalPbi(pbi);
  if (itemIsExt !== pbiIsExt) return false;
  if (itemIsExt) {
    return (
      String(pbi.repository_id) === String(item.repository_id) &&
      String(pbi.issue_id) === String(item.issue_id)
    );
  }
  return extractNativeId(pbi) !== '' && extractNativeId(pbi) === extractNativeId(item);
}

export function toPbiSelectionPayload(item, forceExternal = null) {
  const ext = forceExternal === null ? isExternalPbi(item) : forceExternal;
  if (ext) {
    return {
      repository_id: String(item.repository_id),
      issue_id: String(item.issue_id),
      source_version: String(item.source_version ?? item.version ?? '')
    };
  }
  return {
    source: 'native',
    item_id: extractNativeId(item),
    source_version: extractNativeVersion(item)
  };
}

export function formatSavedPbiLabel(pbi) {
  if (!pbi) return '未知項目';
  if (isExternalPbi(pbi)) {
    const num = pbi.issue_number ?? pbi.number ?? pbi.issue_id;
    const title = pbi.title ? ` ${pbi.title}` : '';
    return `[外部] ${pbi.repository_id} #${num}${title}`;
  }
  const id = extractNativeId(pbi);
  const title = pbi.title ? ` ${pbi.title}` : '';
  return `[原生] ${id}${title}`;
}

export function normalizePlanningPayload(raw, fallbackProductId = '') {
  if (!raw?.product?.id || (fallbackProductId && raw.product.id!==fallbackProductId) ||
      !Array.isArray(raw?.backlog?.items) || !Array.isArray(raw?.catalog?.pbis) || !Array.isArray(raw.workflows))
    throw new Error('產品規劃資料缺漏或產品識別不符，請重新讀取。');
  const {product, backlog, catalog, workflows} = raw;
  const seen = new Set();
  const scopedWorkflows = workflows.map(wf => {
    const ref = wf.workflow_ref;
    if (!sameRef(ref,buildWorkflowRef(wf.workflow_id,product.id)) ||
        !Array.isArray(wf.pbis) || !Array.isArray(wf.history) || !Array.isArray(wf.pending_decisions) || !Array.isArray(wf.blocked_tasks))
      throw new Error('工作清單範圍或資料不完整。');
    const key = workflowRefKey(ref);
    if (seen.has(key)) throw new Error('產品規劃含有重複的工作識別。');
    seen.add(key);
    return {
      ...wf,
      blocked_tasks: wf.blocked_tasks.length,
      pending_decisions: wf.pending_decisions.length
    };
  });

  return {
    product,
    backlog,
    catalog,
    workflows: scopedWorkflows
  };
}

export function generateOperationId(prefix = 'OP') {
  if (typeof globalThis.crypto?.randomUUID === 'function') {
    return `${prefix}-${globalThis.crypto.randomUUID()}`;
  }
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
}

export function readUrlState() {
  if (typeof window === 'undefined') {
    return { board: 'workflows', workflowId: '', productId: '' };
  }
  const params = new URLSearchParams(window.location.search);
  const hash = window.location.hash ? window.location.hash.replace(/^#/, '') : '';
  return {
    board: params.get('board') || '',
    workflowId: params.get('workflow') || '',
    productId: decodeURIComponent(hash)
  };
}

export function writeUrlState({ board, workflowId, productId, replace = false }) {
  if (typeof window === 'undefined' || !permitBoardNavigation()) return false;
  const url = new URL(window.location.href);
  if (board) {
    url.searchParams.set('board', board);
  } else {
    url.searchParams.delete('board');
  }
  if (workflowId) {
    url.searchParams.set('workflow', workflowId);
  } else {
    url.searchParams.delete('workflow');
  }
  if (productId) {
    url.hash = `#${encodeURIComponent(productId)}`;
  }
  for (const key of ['repo','issue','item']) url.searchParams.delete(key);
  const method = replace ? 'replaceState' : 'pushState';
  window.history[method]({}, '', url.toString());
  window.dispatchEvent(new PopStateEvent('popstate'));
  return true;
}

export function permitBoardNavigation() {
  return window.dispatchEvent(new Event('board:before-navigation',{cancelable:true}));
}

export async function sha256Utf8(text) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return 'sha256:' + Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('');
}

export async function fetchProductPlanning(productId, signal) {
  const id = encodeURIComponent(String(productId));
  const res = await fetch(`/api/local/products/${id}/planning`, { signal });
  if (!res.ok) {
    const text = await res.text().catch(() => '');
    throw new Error(text || `讀取產品規劃失敗 (HTTP ${res.status})`);
  }
  const json = await res.json();
  return normalizePlanningPayload(json, String(productId));
}

export function createPlanningOperationRequest({ productId, workflowId, operationId, body }) {
  const url = `/api/local/products/${encodeURIComponent(String(productId))}/workflows/${encodeURIComponent(String(workflowId))}/operations/${encodeURIComponent(String(operationId))}`;
  return {
    url,
    method: 'PUT',
    bodyString: JSON.stringify(body),
    operationId,
    target: { productId: String(productId), workflowId: String(workflowId) },
    label: `${body.type} (${workflowId})`
  };
}

export function createCollaborationCommandRequest({
  workflowRef,
  operationId,
  expectedRevision,
  command,
  payload
}) {
  const envelope = {
    service_contract_version: COLLABORATION_CONTRACT_VERSION,
    schema_version: COLLABORATION_SCHEMA_VERSION,
    workflow_ref: workflowRef,
    operation_id: operationId,
    expected_revision: expectedRevision,
    command,
    payload: payload ?? {}
  };
  return {
    url: '/api/local/collaboration/commands',
    method: 'POST',
    bodyString: JSON.stringify(envelope),
    operationId,
    target: {
      productId: String(workflowRef?.project_id ?? ''),
      workflowId: String(workflowRef?.workflow_id ?? '')
    },
    label: `${command} (${workflowRef?.workflow_id ?? ''})`
  };
}

function sameRef(actual, expected) {
  return actual && expected && ['workflow_id','project_id','store_id','namespace','record_kind'].every(k => actual[k] === expected[k]);
}

function canonical(value) {
  if (Array.isArray(value)) return '[' + value.map(canonical).join(',') + ']';
  if (value && typeof value === 'object') return '{' + Object.keys(value).sort().map(key => JSON.stringify(key) + ':' + canonical(value[key])).join(',') + '}';
  return JSON.stringify(value);
}

export async function sendPreparedOperation(op, signal) {
  const body = JSON.parse(op.bodyString);
  const ref = buildWorkflowRef(op.target.workflowId, op.target.productId);
  const raw = op.method === 'POST' ? body : {
    command: body.type, operation_id: op.operationId, workflow_ref: ref, expected_revision: body.expectedRevision, payload: body
  };
  const authority = {owner_id:'local-owner', actor:{subject_id:'local-owner',kind:'agent',binding_id:'local-board'}};
  const purpose = op.method === 'POST' ? 'workflow-board-command-v2' : 'workflow-board-planning';
  try {
    const digest = await sha256Utf8(canonical({purpose, authority, command:raw}));
    function verifyReceipt(value) {
      if (!sameRef(value?.workflow_ref,ref) || value.operation_id !== op.operationId || value.request_digest !== digest ||
          value.service_contract_version !== COLLABORATION_CONTRACT_VERSION || value.schema_version !== COLLABORATION_SCHEMA_VERSION)
        return null;
      if (value.accepted === true && value.before_revision === raw.expected_revision && value.revision === raw.expected_revision+1)
        return {outcome:'accepted',receipt:value};
      if (value.accepted === false && value.expected_revision === raw.expected_revision && value.failure?.error)
        return {outcome:'rejected',errorCode:value.failure.error,message:value.failure.error,receipt:value};
      return null;
    }
    if (op.status === 'ambiguous') {
      const known = await sendCollaborationQuery({workflowRef:ref, query:'operation.get', payload:{operation_id:op.operationId}, signal});
      if (known.outcome !== 'unknown') {
        const recorded = verifyReceipt(known.receipt);
        if (!recorded || recorded.outcome !== known.outcome) throw new Error('原操作的回條不符。');
      }
    }
    const res = await fetch(op.url, {method:op.method, headers:{'Content-Type':'application/json'}, body:op.bodyString, signal});
    const value = await res.json();
    const recorded = verifyReceipt(value);
    if (recorded && res.ok === (recorded.outcome === 'accepted')) return recorded;
    if ([400,403,404,409,413,422].includes(res.status) && value.error && !('accepted' in value) && !('operation_id' in value))
      return {outcome:'rejected',errorCode:value.error,message:value.error};
  } catch (error) {
    if (signal?.aborted) throw error;
  }
  return {outcome:'ambiguous',errorCode:'receipt_unconfirmed',message:'尚未確認操作結果，請用同一請求查回並重送。'};
}

export async function sendCollaborationQuery({workflowRef, query, payload={}, signal}) {
  const scope = ['workflow.find','capabilities'].includes(query) ?
    {store_id:workflowRef.store_id,namespace:workflowRef.namespace,project_id:workflowRef.project_id} : {workflow_ref:workflowRef};
  const body = {service_contract_version:COLLABORATION_CONTRACT_VERSION,schema_version:COLLABORATION_SCHEMA_VERSION,query,payload:{...payload,...scope}};
  const res = await fetch('/api/local/collaboration/queries', {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body),signal});
  const value = await res.json();
  if (!res.ok) throw new Error(value.error || '查詢失敗 HTTP ' + res.status);
  if (query === 'operation.get') {
    const scoped = value.receipt || value;
    if (!sameRef(scoped.workflow_ref,workflowRef) || scoped.operation_id !== payload.operation_id)
      throw new Error('回條與原始工作不符。');
    return value;
  }
  if (query === 'capabilities' || query === 'workflow.find') return value;
  if (!sameRef(value.workflow_ref,workflowRef)) throw new Error('讀回的工作識別不符。');
  if (query === 'context.page' && (value.section !== payload.section || !Number.isInteger(value.revision))) throw new Error('讀回的分頁不符。');
  if (query === 'workflow.context' && (value.service_contract_version !== COLLABORATION_CONTRACT_VERSION || value.schema_version !== COLLABORATION_SCHEMA_VERSION || !Number.isInteger(value.revision))) throw new Error('工作快照版本不符。');
  if (query === 'task.read' && (value.snapshot_revision !== payload.at_revision || value.summary?.id !== payload.task_id || value.summary?.definition_revision !== payload.definition_revision)) throw new Error('工作定義版次不符。');
  if (query === 'decision.read' && (value.snapshot_revision !== payload.at_revision || value.decision?.id !== payload.decision_id || value.decision?.revision !== payload.decision_revision)) throw new Error('決策版次不符。');
  if (query === 'document.read' && (value.ref?.document_id !== payload.document_ref.document_id || value.ref?.revision !== payload.document_ref.revision || value.ref?.content_hash !== payload.document_ref.content_hash || typeof value.content !== 'string' || await sha256Utf8(value.content) !== value.ref.content_hash)) throw new Error('文件版次或內容雜湊不符。');
  return value;
}

export async function loadWorkflowContext(workflowRef, signal) {
  const result = await sendCollaborationQuery({workflowRef,query:'workflow.context',payload:{limit:20}, signal});
  for (const section of ['tasks','decisions','handoffs']) {
    let page = result[section];
    const records = [];
    const seen = new Set();
    const total = page.total;
    while (true) {
      if (page.total !== total || !Array.isArray(page.items) || records.length + page.items.length > total)
        throw new Error('工作分頁筆數不符。');
      records.push(...page.items);
      if (!page.has_more) break;
      if (!page.items.length || !page.cursor || seen.has(page.cursor)) throw new Error('工作分頁無法前進。');
      seen.add(page.cursor);
      const next = await sendCollaborationQuery({workflowRef,query:'context.page',payload:{section,cursor:page.cursor},signal});
      if (next.revision !== result.revision) throw new Error('分頁工作快照已變更。');
      page = next.page;
    }
    if (records.length !== total) throw new Error('未讀完同一份工作快照。');
    result[section] = records;
  }
  return result;
}
