export const PAGE_LIMIT = 30;

export const HUMAN_CONTRACT_VERSION = 'framework-board/1';

export const MAX_COMMAND_BYTES_HUMAN = 300000;

export const MAX_COMMAND_BYTES_LOCAL = 2 * 1024 * 1024;

export const MAX_DOC_CONTENT_BYTES = 256000;

export const MAX_LOG_BYTES = 32000;

export const MAX_OPERATION_ID_LEN = 160;

export const LARGE_PREVIEW_CHAR_LIMIT = 300000;

export const DEFAULT_STRUCT_MAX_DEPTH = 4;

export const DEFAULT_STRUCT_MAX_NODES = 120;

export const HUMAN_COMMANDS = [
  'create_workflow',
  'update_workflow',
  'add_task',
  'transition',
  'document',
  'log',
  'handoff',
  'evidence',
];

export const LOCAL_COMMANDS = [
  'create_workflow',
  'update_workflow',
  'add_step',
  'update_step',
  'approve',
  'document',
  'evidence',
  'log',
  'handoff',
];

export const EVIDENCE_OUTCOMES = ['passed', 'failed', 'interrupted', 'blocked', 'not_run'];

export const LOCAL_TRANSITIONS = {
  planned: ['active'],
  active: ['blocked', 'completed'],
  blocked: ['active'],
  completed: [],
};

export const FINDING_STATUSES = ['addressed', 'no_findings'];

export const DOC_ACTIONS = ['create', 'revise', 'rename', 'archive'];

export const DOC_RELATIONS = ['erratum', 'addendum', 'successor'];

const STATUS_MAP = {
  pending: '待處理',
  planned: '已規劃',
  in_progress: '進行中',
  active: '進行中',
  deferred: '已延期',
  paused: '已暫停',
  blocked: '受阻',
  completed: '已完成',
  closed: '已結案',
  done: '已完成（歷史狀態）',
  cancelled: '已取消',
  canceled: '已取消',
};

export const TABS = [
  { id: 'overview', label: '概覽' },
  { id: 'tasks', label: '步驟' },
  { id: 'documents', label: '文件' },
  { id: 'logs', label: '日誌' },
  { id: 'handoff', label: '交接' },
  { id: 'evidence', label: '證據' },
];

export function mapStatusLabel(rawStatus) {
  const key = String(rawStatus || '').trim().toLowerCase();
  return STATUS_MAP[key] || (rawStatus ? String(rawStatus) : '未知');
}

export function isHistoricalDone(rawStatus) {
  return String(rawStatus || '').trim().toLowerCase() === 'done';
}

export function getWorkflowId(wf) {
  if (!wf || typeof wf !== 'object') return '';
  return String(wf.id || wf.workflow_id || '');
}

export function getWorkflowTasks(wf) {
  if (!wf || typeof wf !== 'object') return [];
  if (Array.isArray(wf.tasks)) return wf.tasks;
  if (Array.isArray(wf.steps)) return wf.steps;
  if (wf.steps && typeof wf.steps === 'object') return Object.values(wf.steps);
  return [];
}

export function getUnparsedTasks(wf) {
  if (!wf || typeof wf !== 'object') return [];
  if (Array.isArray(wf.unparsed_tasks)) return wf.unparsed_tasks;
  if (Array.isArray(wf.unparsedTasks)) return wf.unparsedTasks;
  return [];
}

export function summarizeWorkflowStats(wf) {
  const tasks = getWorkflowTasks(wf);
  const unparsed = getUnparsedTasks(wf);
  let completedCount = 0;
  let hasHistoricalDoneTask = false;
  tasks.forEach((t) => {
    const st = String(t && t.status ? t.status : '').toLowerCase();
    if (st === 'completed' || st === 'done') completedCount += 1;
    if (st === 'done') hasHistoricalDoneTask = true;
  });
  const docCount = Array.isArray(wf && wf.documents)
    ? wf.documents.length
    : wf && wf.documents && typeof wf.documents === 'object'
      ? Object.keys(wf.documents).length
      : Number((wf && (wf.document_count ?? wf.documents_count)) || 0);
  const rawStatus = String((wf && (wf.status || wf.state)) || 'unknown');
  return {
    totalTasks: tasks.length,
    completedTasks: completedCount,
    hasHistoricalDone: hasHistoricalDoneTask || isHistoricalDone(rawStatus),
    hasUnparsedTasks: unparsed.length > 0 || Boolean(wf && wf.has_unparsed_tasks),
    unparsedCount: unparsed.length,
    docCount,
    rawStatus,
    mappedStatus: mapStatusLabel(rawStatus),
  };
}

export function isSourceSnapshot(wf, context) {
  if (!wf || typeof wf !== 'object') return false;
  return Boolean(
    wf.read_only ||
      wf.readOnly ||
      wf.is_snapshot ||
      wf.source_snapshot ||
      wf.profile === 'snapshot' ||
      wf.origin === 'snapshot' ||
      (context && (context.read_only || context.readOnly || context.is_snapshot))
  );
}

export function normalizeDocumentIndex(context, wf) {
  const raw =
    (wf && wf.documents) ||
    (context && context.document_index) ||
    [];
  const list = Array.isArray(raw)
    ? raw
    : raw && typeof raw === 'object'
      ? Object.entries(raw).map(([key, val]) => ({
          id: key,
          ...(val && typeof val === 'object' ? val : {}),
        }))
      : [];

  const requiredSet = new Set(
    Array.isArray(wf && wf.required_documents)
      ? wf.required_documents.map((x) => String(x))
      : []
  );

  return list.map((item, idx) => {
    const id = String(item.id || item.document_id || item.path || `doc-${idx + 1}`);
    const name = String(item.name || item.title || id);
    const savedPath = String(item.path || item.source_path || item.saved_path || id);
    const kind = String(item.kind || item.content_type || inferKindFromPath(savedPath || name));
    const revisions = normalizeRevisionsList(item);
    const latestRev = revisions.length > 0 ? revisions[revisions.length - 1] : null;
    const required = Boolean(item.required || requiredSet.has(id));
    const deleted = Boolean(item.deleted || item.archived || item.tombstone);
    return {
      id,
      name,
      path: savedPath,
      kind,
      category: categorizeDocument(kind, savedPath, item),
      required,
      deleted,
      deleted_at: item.deleted_at || item.archived_at || null,
      revisions,
      latest_revision: Number(item.latest_revision || (latestRev ? latestRev.revision : 0)),
      first_revision: revisions.length > 0 ? revisions[0] : null,
      latest_meta: latestRev,
      summary: item.summary || item.fallback_summary || null,
      raw: item,
    };
  });
}

function normalizeRevisionsList(item) {
  if (Array.isArray(item.revisions) && item.revisions.length > 0) {
    return item.revisions
      .map((r, idx) => {
        if (typeof r === 'number') {
          return { revision: r, sha256: null, final: false, relation: null, created_at: null };
        }
        return {
          revision: Number(r.revision || r.rev || idx + 1),
          sha256: r.sha256 || r.content_hash || r.hash || null,
          final: Boolean(r.final),
          relation: r.relation || null,
          created_at: r.created_at || r.at || null,
          author: r.author || r.principal || null,
          role: r.role || null,
        };
      })
      .filter((r) => Number.isInteger(r.revision) && r.revision >= 1)
      .sort((a, b) => a.revision - b.revision);
  }
  const count = Number(item.latest_revision || item.revision_count || item.revision || 0);
  if (Number.isInteger(count) && count >= 1) {
    const out = [];
    for (let i = 1; i <= count; i += 1) {
      out.push({
        revision: i,
        sha256: i === count ? item.sha256 || item.content_hash || item.hash || null : null,
        final: i === count ? Boolean(item.final) : false,
        relation: i === count ? item.relation || null : null,
        created_at: i === count ? item.updated_at || item.created_at || null : null,
        author: null,
        role: null,
      });
    }
    return out;
  }
  return [];
}

function inferKindFromPath(pathStr) {
  const lower = String(pathStr || '').toLowerCase();
  if (lower.endsWith('.md') || lower.endsWith('.markdown')) return 'markdown';
  if (lower.endsWith('.json')) return 'json';
  if (lower.endsWith('.yaml') || lower.endsWith('.yml')) return 'yaml';
  if (
    lower.endsWith('.js') ||
    lower.endsWith('.jsx') ||
    lower.endsWith('.ts') ||
    lower.endsWith('.tsx') ||
    lower.endsWith('.cs') ||
    lower.endsWith('.py') ||
    lower.endsWith('.sh') ||
    lower.endsWith('.sql') ||
    lower.endsWith('.xml') ||
    lower.endsWith('.html') ||
    lower.endsWith('.css')
  ) {
    return 'code';
  }
  if (lower.endsWith('.txt') || lower.endsWith('.log')) return 'text';
  return 'markdown';
}

export function categorizeDocument(kind, savedPath, item) {
  const explicit = String((item && item.category) || '').toLowerCase();
  if (explicit === 'report' || explicit === 'document') return 'report';
  if (explicit === 'structured' || explicit === 'record') return 'structured';
  if (explicit === 'attachment' || explicit === 'other') return 'attachment';
  const k = String(kind || '').toLowerCase();
  const p = String(savedPath || '').toLowerCase();
  if (k.includes('markdown') || p.endsWith('.md') || p.endsWith('.markdown')) return 'report';
  if (
    k.includes('json') ||
    k.includes('yaml') ||
    p.endsWith('.json') ||
    p.endsWith('.yaml') ||
    p.endsWith('.yml')
  ) {
    return 'structured';
  }
  return 'attachment';
}
