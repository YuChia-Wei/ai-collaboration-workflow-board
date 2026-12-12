import React, { useState, useEffect, useRef, useMemo, useCallback } from 'react';
import './records.css';
import { S } from "./recordStyles.js";
import { PAGE_LIMIT, HUMAN_CONTRACT_VERSION, MAX_COMMAND_BYTES_HUMAN, MAX_COMMAND_BYTES_LOCAL, MAX_DOC_CONTENT_BYTES, MAX_LOG_BYTES, MAX_OPERATION_ID_LEN, LARGE_PREVIEW_CHAR_LIMIT, DEFAULT_STRUCT_MAX_DEPTH, DEFAULT_STRUCT_MAX_NODES, HUMAN_COMMANDS, LOCAL_COMMANDS, EVIDENCE_OUTCOMES, FINDING_STATUSES, DOC_ACTIONS, DOC_RELATIONS, TABS, mapStatusLabel, isHistoricalDone, getWorkflowId, getWorkflowTasks, getUnparsedTasks, summarizeWorkflowStats, isSourceSnapshot, normalizeDocumentIndex } from "./recordModels.js";
import { utf8ByteLength, generateOperationId, computeSha256Hex, stableJsonStringify, validReceipt, readPendingCommand, writePendingCommand, clearPendingCommand, getCommandTemplate, buildEnvelope, validateEnvelopeClient, fetchJsonSafe, triggerFileDownload, parseLinesToNonEmptyArray } from "./recordCommands.js";
import { sanitizeSafeExternalUrl, extractTrustedRepoCommit, SafeMarkdownView, parseJsonWithDiagnostics, parseYamlWithDiagnostics, StructuredValueTree } from "./documentViews.jsx";

export function WorkRecords({ product, canPlan }) {
  const productId = product && product.id ? String(product.id) : '';
  const productName = (product && (product.name || product.title)) || productId || '未命名產品';

  const [mode, setMode] = useState('human');
  const [localNamespace, setLocalNamespace] = useState('demo');
  const [localToken, setLocalToken] = useState('');
  const [showToken, setShowToken] = useState(false);

  const [queryText, setQueryText] = useState('');
  const [statusFilter, setStatusFilter] = useState('');
  const [externalLinkFilter, setExternalLinkFilter] = useState('');
  const [offset, setOffset] = useState(0);

  const [workflows, setWorkflows] = useState([]);
  const [totalWorkflows, setTotalWorkflows] = useState(0);
  const [listLoading, setListLoading] = useState(false);
  const [listError, setListError] = useState('');

  const [selectedWorkflowId, setSelectedWorkflowId] = useState('');
  const [contextData, setContextData] = useState(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [detailError, setDetailError] = useState('');

  const [activeTab, setActiveTab] = useState('overview');
  const [activeToolPanel, setActiveToolPanel] = useState('none');

  const [selectedDocId, setSelectedDocId] = useState('');
  const [selectedDocRev, setSelectedDocRev] = useState(0);
  const [docViewMode, setDocViewMode] = useState('preview');
  const [docExpandAllLarge, setDocExpandAllLarge] = useState(false);
  const [docStructDepth, setDocStructDepth] = useState(DEFAULT_STRUCT_MAX_DEPTH);
  const [docStructNodes, setDocStructNodes] = useState(DEFAULT_STRUCT_MAX_NODES);
  const [docContentState, setDocContentState] = useState({
    loading: false,
    error: '',
    data: null,
    hashStatus: 'idle',
    computedHash: null,
    expectedHash: null,
    revMismatch: false,
  });

  const [pendingCmd, setPendingCmd] = useState(null);
  const [cmdSubmitting, setCmdSubmitting] = useState(false);
  const [cmdBanner, setCmdBanner] = useState(null);
  const [lastReceipt, setLastReceipt] = useState(null);
  const [casConflict, setCasConflict] = useState(null);

  const [receiptLookupId, setReceiptLookupId] = useState('');
  const [receiptLookupResult, setReceiptLookupResult] = useState(null);
  const [receiptLookupLoading, setReceiptLookupLoading] = useState(false);

  const [editorType, setEditorType] = useState('create_workflow');
  const [editorWorkflowId, setEditorWorkflowId] = useState('');
  const [editorOperationId, setEditorOperationId] = useState(() => generateOperationId('cmd'));
  const [editorExpectedRev, setEditorExpectedRev] = useState('0');
  const [editorClient, setEditorClient] = useState('board-web');
  const [editorSession, setEditorSession] = useState('');
  const [editorPayloadText, setEditorPayloadText] = useState(() =>
    JSON.stringify(getCommandTemplate('human', 'create_workflow', null), null, 2)
  );

  const [createForm, setCreateForm] = useState({
    workflow_id: '',
    title: '',
    goal: '',
    workflow_kind: 'feature',
    owner_skill: '',
    authorized_scope: '',
    next_step: '',
    next_owner: '',
  });
  const [updateForm, setUpdateForm] = useState({
    title: '',
    goal: '',
    workflow_kind: '',
    owner_skill: '',
    authorized_scope: '',
    next_step: '',
    next_owner: '',
  });
  const [taskForm, setTaskForm] = useState({
    id: '',
    title: '',
    owner_skill: '',
    dependencies: [],
  });
  const [transitionForm, setTransitionForm] = useState({
    task_id: '',
    status: '',
    result_summary: '',
    finding_status: '',
    deferred_reason: '',
    resume_condition: '',
    evidence_ids: [],
    next_task_id: '',
    workflow_status: '',
    workflow_result: '',
    workflow_finding_status: '',
    next_step: '',
    next_owner: '',
  });
  const [docForm, setDocForm] = useState({
    action: 'create',
    id: '',
    name: '',
    content: '',
    required: false,
    final: false,
    relation: '',
  });
  const [logFormText, setLogFormText] = useState('');
  const [handoffForm, setHandoffForm] = useState({
    next_step: '',
    next_owner: '',
    blockersText: '',
    failuresText: '',
    limitationsText: '',
  });
  const [evidenceForm, setEvidenceForm] = useState({
    id: '',
    command: '',
    result: '',
    outcome: 'passed',
    environmentText: '{}',
    source_commit: '',
  });

  const [portabilityStatus, setPortabilityStatus] = useState({ loading: false, error: '', info: '' });
  const [importText, setImportText] = useState('');
  const [preflightResult, setPreflightResult] = useState(null);
  const [restoreNamespace, setRestoreNamespace] = useState('demo');
  const [restoreConfirmed, setRestoreConfirmed] = useState(false);

  const listSerialRef = useRef(0);
  const detailSerialRef = useRef(0);
  const docSerialRef = useRef(0);
  const listAbortRef = useRef(null);
  const detailAbortRef = useRef(null);
  const docAbortRef = useRef(null);

  const activeNamespace = mode === 'local' ? (localNamespace.trim() || 'demo') : '';

  const apiBase = useMemo(() => {
    if (!productId) return '';
    return `/api/local/products/${encodeURIComponent(productId)}/records/${mode}`;
  }, [productId, mode]);

  const buildUrl = useCallback(
    (path, params) => {
      const qs = new URLSearchParams();
      if (mode === 'local') {
        qs.set('namespace', activeNamespace || 'demo');
      } else if (activeNamespace) {
        qs.set('namespace', activeNamespace);
      }
      if (params && typeof params === 'object') {
        Object.entries(params).forEach(([k, v]) => {
          if (v !== undefined && v !== null && String(v) !== '') {
            qs.set(k, String(v));
          }
        });
      }
      const query = qs.toString();
      return `${apiBase}${path}${query ? `?${query}` : ''}`;
    },
    [apiBase, mode, activeNamespace]
  );

  const buildHeaders = useCallback(
    (hasJsonBody) => {
      const headers = { Accept: 'application/json' };
      if (hasJsonBody) {
        headers['Content-Type'] = 'application/json';
      }
      if (mode === 'local' && localToken.trim()) {
        headers.Authorization = `Bearer ${localToken.trim()}`;
      }
      return headers;
    },
    [mode, localToken]
  );

  useEffect(() => {
    setPendingCmd(readPendingCommand(productId, mode, activeNamespace));
    setCasConflict(null);
    setCmdBanner(null);
    setLastReceipt(null);
    setSelectedWorkflowId('');
    setContextData(null);
    setSelectedDocId('');
    setSelectedDocRev(0);
    setDocContentState({
      loading: false,
      error: '',
      data: null,
      hashStatus: 'idle',
      computedHash: null,
      expectedHash: null,
      revMismatch: false,
    });
    setOffset(0);
    const defaultType = mode === 'local' ? LOCAL_COMMANDS[0] : HUMAN_COMMANDS[0];
    setEditorType(defaultType);
    setEditorPayloadText(JSON.stringify(getCommandTemplate(mode, defaultType, null), null, 2));
    setRestoreNamespace(mode === 'local' ? localNamespace.trim() || 'demo' : '');
    setPreflightResult(null);
    setRestoreConfirmed(false);
  }, [productId, mode, activeNamespace]);

  const fetchWorkflows = useCallback(async () => {
    if (!apiBase) return;
    if (listAbortRef.current) listAbortRef.current.abort();
    const controller = new AbortController();
    listAbortRef.current = controller;
    const serial = ++listSerialRef.current;

    setListLoading(true);
    setListError('');

    const url = buildUrl('/workflows', {
      q: queryText.trim(),
      status: statusFilter,
      external_link: mode === 'local' ? externalLinkFilter.trim() : '',
      offset,
      limit: PAGE_LIMIT,
    });

    const result = await fetchJsonSafe(url, {
      method: 'GET',
      headers: buildHeaders(false),
      credentials: mode === 'human' ? 'same-origin' : 'omit',
      signal: controller.signal,
    });

    if (result.aborted || serial !== listSerialRef.current) return;
    setListLoading(false);

    if (!result.ok) {
      setListError(result.errorText);
      return;
    }

    const list = Array.isArray(result.data?.workflows)
      ? result.data.workflows
      : Array.isArray(result.data)
        ? result.data
        : [];
    const total = Number(result.data?.total ?? list.length);
    setWorkflows(list);
    setTotalWorkflows(Number.isFinite(total) ? total : list.length);
  }, [apiBase, buildUrl, buildHeaders, mode, queryText, statusFilter, externalLinkFilter, offset]);

  useEffect(() => {
    fetchWorkflows();
    return () => {
      if (listAbortRef.current) listAbortRef.current.abort();
    };
  }, [fetchWorkflows]);

  const fetchWorkflowContext = useCallback(
    async (wfId) => {
      if (!apiBase || !wfId) return;
      if (detailAbortRef.current) detailAbortRef.current.abort();
      const controller = new AbortController();
      detailAbortRef.current = controller;
      const serial = ++detailSerialRef.current;

      setDetailLoading(true);
      setDetailError('');

      const url = buildUrl(`/workflows/${encodeURIComponent(wfId)}/context`);
      const result = await fetchJsonSafe(url, {
        method: 'GET',
        headers: buildHeaders(false),
        credentials: mode === 'human' ? 'same-origin' : 'omit',
        signal: controller.signal,
      });

      if (result.aborted || serial !== detailSerialRef.current) return;
      setDetailLoading(false);

      if (!result.ok) {
        setDetailError(result.errorText);
        return;
      }

      setContextData(result.data || null);
      const wf = result.data?.workflow || result.data;
      if (wf && typeof wf === 'object') {
        setUpdateForm({
          title: wf.title || '',
          goal: wf.goal || '',
          workflow_kind: wf.workflow_kind || '',
          owner_skill: wf.owner_skill || '',
          authorized_scope: wf.authorized_scope || '',
          next_step: wf.next_step || '',
          next_owner: wf.next_owner || '',
        });
        setHandoffForm((prev) => ({
          ...prev,
          next_step: wf.next_step || prev.next_step,
          next_owner: wf.next_owner || prev.next_owner,
        }));
      }
    },
    [apiBase, buildUrl, buildHeaders, mode]
  );

  useEffect(() => {
    docSerialRef.current++;
    docAbortRef.current?.abort();
    if (!selectedWorkflowId) {
      setContextData(null);
      setDetailError('');
      return;
    }
    setSelectedDocId('');
    setSelectedDocRev(0);
    setDocContentState({
      loading: false,
      error: '',
      data: null,
      hashStatus: 'idle',
      computedHash: null,
      expectedHash: null,
      revMismatch: false,
    });
    fetchWorkflowContext(selectedWorkflowId);
    return () => {
      if (detailAbortRef.current) detailAbortRef.current.abort();
      docAbortRef.current?.abort();
      docSerialRef.current++;
    };
  }, [selectedWorkflowId, fetchWorkflowContext]);

  const workflow = useMemo(() => {
    if (!contextData) return null;
    return contextData.workflow && typeof contextData.workflow === 'object'
      ? contextData.workflow
      : contextData;
  }, [contextData]);

  const wfRevision = Number(workflow?.revision ?? 0);
  const wfStats = useMemo(() => summarizeWorkflowStats(workflow), [workflow]);
  const readOnlySnapshot = useMemo(() => isSourceSnapshot(workflow, contextData), [workflow, contextData]);
  const canMutate = Boolean(canPlan) && !readOnlySnapshot;
  const documents = useMemo(() => normalizeDocumentIndex(contextData, workflow), [contextData, workflow]);
  const tasks = useMemo(() => getWorkflowTasks(workflow), [workflow]);
  const unparsedTasks = useMemo(() => getUnparsedTasks(workflow), [workflow]);
  const events = useMemo(() => (Array.isArray(contextData?.events) ? contextData.events : []), [contextData]);
  const logs = useMemo(() => {
    if (Array.isArray(workflow?.logs)) return workflow.logs;
    if (Array.isArray(contextData?.logs)) return contextData.logs;
    return [];
  }, [workflow, contextData]);
  const handoffs = useMemo(() => {
    if (Array.isArray(workflow?.handoffs)) return workflow.handoffs;
    if (Array.isArray(contextData?.handoffs)) return contextData.handoffs;
    return [];
  }, [workflow, contextData]);
  const evidences = useMemo(() => {
    if (Array.isArray(workflow?.evidence)) return workflow.evidence;
    if (Array.isArray(workflow?.evidences)) return workflow.evidences;
    if (workflow?.evidences && typeof workflow.evidences === 'object') {
      return Object.entries(workflow.evidences).map(([id, v]) => ({ id, ...v }));
    }
    if (workflow?.evidence && typeof workflow.evidence === 'object') {
      return Object.entries(workflow.evidence).map(([id, v]) => ({ id, ...v }));
    }
    return [];
  }, [workflow]);

  const missingRequiredDocs = useMemo(() => {
    const reqList = Array.isArray(workflow?.required_documents) ? workflow.required_documents : [];
    const activeIds = new Set(documents.filter((d) => !d.deleted).map((d) => d.id));
    return reqList.filter((reqId) => !activeIds.has(String(reqId)));
  }, [workflow, documents]);

  const selectedDoc = useMemo(
    () => documents.find((d) => d.id === selectedDocId) || null,
    [documents, selectedDocId]
  );

  const loadDocumentRevision = useCallback(
    async (docEntry, revNumber) => {
      if (!apiBase || !selectedWorkflowId || !docEntry) return;
      const rev = Number(revNumber);
      if (!Number.isInteger(rev) || rev < 1) return;

      if (docAbortRef.current) docAbortRef.current.abort();
      const controller = new AbortController();
      docAbortRef.current = controller;
      const serial = ++docSerialRef.current;

      const revMeta = docEntry.revisions.find((r) => r.revision === rev) || null;
      const expectedHash = revMeta?.sha256 || null;

      setSelectedDocId(docEntry.id);
      setSelectedDocRev(rev);
      setDocExpandAllLarge(false);
      setDocStructDepth(DEFAULT_STRUCT_MAX_DEPTH);
      setDocStructNodes(DEFAULT_STRUCT_MAX_NODES);
      setDocContentState({
        loading: true,
        error: '',
        data: null,
        hashStatus: 'checking',
        computedHash: null,
        expectedHash,
        revMismatch: false,
      });

      const url = buildUrl(
        `/documents/${encodeURIComponent(docEntry.id)}/${rev}`,
        { workflow_id: selectedWorkflowId }
      );
      const result = await fetchJsonSafe(url, {
        method: 'GET',
        headers: buildHeaders(false),
        credentials: mode === 'human' ? 'same-origin' : 'omit',
        signal: controller.signal,
      });

      if (result.aborted || serial !== docSerialRef.current) return;

      if (!result.ok) {
        setDocContentState({
          loading: false,
          error: result.errorText,
          data: null,
          hashStatus: 'error',
          computedHash: null,
          expectedHash,
          revMismatch: false,
        });
        return;
      }

      const payload = result.data || {};
      const content = typeof payload.content === 'string' ? payload.content : '';
      const returnedRev = payload.revision;
      const revMismatch = returnedRev !== rev || (payload.document_id && payload.document_id !== docEntry.id);
      const serverHash = payload.hash;

      const digest = await computeSha256Hex(content);
      if (serial !== docSerialRef.current) return;

      let hashStatus = 'unverified';
      if (!digest.supported) {
        hashStatus = 'unsupported';
      } else if (!serverHash || !expectedHash || typeof payload.content !== 'string') {
        hashStatus = 'missing_expected';
      } else if (digest.hash.toLowerCase() === String(serverHash).toLowerCase()) {
        hashStatus = expectedHash && String(expectedHash).toLowerCase() !== digest.hash.toLowerCase()
          ? 'mismatch'
          : 'verified';
      } else {
        hashStatus = 'mismatch';
      }

      setDocContentState({
        loading: false,
        error: hashStatus === 'verified' && !revMismatch ? '' : '無法核對所選修訂的原文。',
        data: hashStatus === 'verified' && !revMismatch ? {
          ...payload,
          content,
          revision: returnedRev,
          sha256: serverHash,
        } : null,
        hashStatus,
        computedHash: digest.hash,
        expectedHash: expectedHash || serverHash,
        revMismatch,
      });
    },
    [apiBase, selectedWorkflowId, buildUrl, buildHeaders, mode]
  );

  const openDocumentFromLink = useCallback(
    (docEntry) => {
      if (!docEntry) return;
      setActiveTab('documents');
      const targetRev = docEntry.latest_revision >= 1 ? docEntry.latest_revision : 1;
      loadDocumentRevision(docEntry, targetRev);
    },
    [loadDocumentRevision]
  );

  const trustedRepo = useMemo(() => extractTrustedRepoCommit(workflow), [workflow]);

  const submitCommandEnvelope = useCallback(
    async (envelope, options = {}) => {
      const isRetry = Boolean(options.isRetry);
      if (!canPlan) {
        setCmdBanner({ type: 'error', text: '目前權限不允許寫入操作（canPlan=false）。' });
        return false;
      }
      if (!apiBase) return false;

      const validationErr = validateEnvelopeClient(mode, envelope);
      if (validationErr) {
        setCmdBanner({ type: 'error', text: validationErr });
        return false;
      }

      if (pendingCmd && pendingCmd.uncertain && !isRetry) {
        const sameOp =
          pendingCmd.envelope?.operation_id === envelope.operation_id &&
          stableJsonStringify(pendingCmd.envelope) === stableJsonStringify(envelope);
        if (!sameOp) {
          setCmdBanner({
            type: 'warn',
            text: `已有未確認命令（operation_id: ${pendingCmd.envelope.operation_id}），禁止由不同新命令搶用 pending；請先對原命令執行「重試核對」。`,
          });
          return false;
        }
      }

      setCmdSubmitting(true);
      setCasConflict(null);
      setCmdBanner(null);

      const pendingRecord = {
        mode,
        productId,
        namespace: activeNamespace,
        envelope,
        createdAt: isRetry && pendingCmd ? pendingCmd.createdAt : new Date().toISOString(),
        attempts: (isRetry && pendingCmd ? pendingCmd.attempts : 0) + 1,
        uncertain: true,
        lastStatus: null,
        lastError: '',
      };
      writePendingCommand(productId, mode, activeNamespace, pendingRecord);
      setPendingCmd(pendingRecord);

      if (isRetry) {
        const receiptUrl = buildUrl(`/operations/${encodeURIComponent(envelope.operation_id)}`);
        const checkRes = await fetchJsonSafe(receiptUrl, {
          method: 'GET',
          headers: buildHeaders(false),
          credentials: mode === 'human' ? 'same-origin' : 'omit',
        });

        if (checkRes.ok && !(await validReceipt(checkRes.data, envelope))) {
          setCmdSubmitting(false);
          setCmdBanner({ type: 'warn', text: '原操作的回條未通過核對，請確認連線後重試。' });
          return false;
        }
        if (checkRes.ok) {
          const receipt = checkRes.data || {};
          clearPendingCommand(productId, mode, activeNamespace);
          setPendingCmd(null);
          setLastReceipt(receipt);
          setCmdSubmitting(false);
          setCmdBanner({
            type: 'ok',
            text: `重試核對完成：伺服器已受理原命令（operation_id: ${envelope.operation_id}，revision: ${receipt.revision ?? '—'}），未重複送出。`,
          });
          fetchWorkflows();
          if (envelope.workflow_id) {
            setSelectedWorkflowId(envelope.workflow_id);
            fetchWorkflowContext(envelope.workflow_id);
          }
          return true;
        }

        if (checkRes.status !== 404) {
          setCmdSubmitting(false);
          if (checkRes.uncertain) {
            const updated = {
              ...pendingRecord,
              uncertain: true,
              lastStatus: checkRes.status,
              lastError: `核對回執失敗：${checkRes.errorText}`,
            };
            writePendingCommand(productId, mode, activeNamespace, updated);
            setPendingCmd(updated);
            setCmdBanner({
              type: 'warn',
              text: `核對原回執時發生未確認錯誤（${checkRes.errorText}），保留原 operation_id 而不重送 POST。`,
            });
          } else {
            clearPendingCommand(productId, mode, activeNamespace);
            setPendingCmd(null);
            setCmdBanner({
              type: 'error',
              text: `核對原回執被拒絕：${checkRes.errorText}`,
            });
          }
          return false;
        }
      }

      const postUrl = buildUrl('/commands');
      const postRes = await fetchJsonSafe(postUrl, {
        method: 'POST',
        headers: buildHeaders(true),
        credentials: mode === 'human' ? 'same-origin' : 'omit',
        body: JSON.stringify(envelope),
      });

      setCmdSubmitting(false);

      if (postRes.ok && !(await validReceipt(postRes.data, envelope))) {
        setCmdBanner({ type: 'warn', text: '回條與目前的操作不符，請重試核對原命令。' });
        return false;
      }
      if (postRes.ok) {
        clearPendingCommand(productId, mode, activeNamespace);
        setPendingCmd(null);
        setLastReceipt(postRes.data || null);
        setCmdBanner({
          type: 'ok',
          text: `命令已受理（type: ${envelope.type}，operation_id: ${envelope.operation_id}，revision: ${postRes.data?.revision ?? '—'}）。`,
        });
        setEditorOperationId(generateOperationId(envelope.type));
        fetchWorkflows();
        if (envelope.workflow_id) {
          setSelectedWorkflowId(envelope.workflow_id);
          fetchWorkflowContext(envelope.workflow_id);
        }
        return true;
      }

      if (postRes.uncertain) {
        const updated = {
          ...pendingRecord,
          uncertain: true,
          lastStatus: postRes.status,
          lastError: postRes.errorText,
        };
        writePendingCommand(productId, mode, activeNamespace, updated);
        setPendingCmd(updated);
        setCmdBanner({
          type: 'warn',
          text: `提交結果未確認（${postRes.errorText}）。已保存原 operation_id 與完整命令於本次工作階段，請使用「重試核對原命令」。`,
        });
        return false;
      }

      clearPendingCommand(productId, mode, activeNamespace);
      setPendingCmd(null);

      if (postRes.conflict) {
        setCasConflict({
          workflowId: envelope.workflow_id,
          expectedRevision: envelope.expected_revision,
          errorText: postRes.errorText,
          details: postRes.data,
        });
        setCmdBanner({
          type: 'error',
          text: `CAS 版本衝突（${postRes.errorText}）：請先重新讀取最新紀錄核對內容，系統不會自動修改 expected_revision 重播；表單輸入已保留。`,
        });
        return false;
      }

      setCmdBanner({
        type: 'error',
        text: `命令被拒絕：${postRes.errorText}（表單輸入已保留）。`,
      });
      return false;
    },
    [
      canPlan,
      apiBase,
      mode,
      pendingCmd,
      productId,
      activeNamespace,
      buildUrl,
      buildHeaders,
      fetchWorkflows,
      fetchWorkflowContext,
    ]
  );

  const handleLookupReceipt = async (e) => {
    e.preventDefault();
    const opId = receiptLookupId.trim();
    if (!opId || !apiBase) return;
    setReceiptLookupLoading(true);
    setReceiptLookupResult(null);
    const res = await fetchJsonSafe(buildUrl(`/operations/${encodeURIComponent(opId)}`), {
      method: 'GET',
      headers: buildHeaders(false),
      credentials: mode === 'human' ? 'same-origin' : 'omit',
    });
    setReceiptLookupLoading(false);
    setReceiptLookupResult(res);
  };

  const loadIntoCommandEditor = (type, payloadObj, targetWfId, targetRev) => {
    setEditorType(type);
    setEditorWorkflowId(targetWfId ?? selectedWorkflowId ?? '');
    setEditorExpectedRev(String(targetRev ?? wfRevision));
    setEditorOperationId(generateOperationId(type));
    setEditorPayloadText(JSON.stringify(payloadObj || {}, null, 2));
    setActiveToolPanel('command');
  };

  const handleEditorSubmit = async (e) => {
    e.preventDefault();
    let parsedPayload;
    try {
      parsedPayload = JSON.parse(editorPayloadText);
    } catch (err) {
      setCmdBanner({ type: 'error', text: `Payload JSON 語法錯誤：${err.message}` });
      return;
    }
    const revNum = Number(editorExpectedRev);
    if (!Number.isInteger(revNum) || revNum < 0) {
      setCmdBanner({ type: 'error', text: 'expected_revision 必須為非負整數。' });
      return;
    }
    const env = buildEnvelope({
      mode,
      namespace: activeNamespace,
      workflowId: editorWorkflowId,
      operationId: editorOperationId,
      expectedRevision: revNum,
      type: editorType,
      payload: parsedPayload,
      client: editorClient,
      session: editorSession,
    });
    await submitCommandEnvelope(env, { isRetry: false });
  };

  const handleCreateWorkflowSubmit = async (e) => {
    e.preventDefault();
    const payload = {
      title: createForm.title.trim(),
      goal: createForm.goal.trim(),
      workflow_kind: createForm.workflow_kind.trim(),
      owner_skill: createForm.owner_skill.trim(),
      authorized_scope: createForm.authorized_scope.trim(),
      next_step: createForm.next_step.trim(),
      next_owner: createForm.next_owner.trim(),
    };
    const env = buildEnvelope({
      mode,
      namespace: activeNamespace,
      workflowId: createForm.workflow_id.trim(),
      operationId: generateOperationId('create'),
      expectedRevision: 0,
      type: 'create_workflow',
      payload,
      client: editorClient,
      session: editorSession,
    });
    const ok = await submitCommandEnvelope(env);
    if (ok) {
      setActiveToolPanel('none');
    }
  };

  const handleUpdateWorkflowSubmit = async (e) => {
    e.preventDefault();
    if (!selectedWorkflowId) return;
    const payload = {};
    ['title', 'goal', 'workflow_kind', 'owner_skill', 'authorized_scope', 'next_step', 'next_owner'].forEach((k) => {
      if (String(updateForm[k] || '').trim()) {
        payload[k] = String(updateForm[k]).trim();
      }
    });
    const env = buildEnvelope({
      mode,
      namespace: activeNamespace,
      workflowId: selectedWorkflowId,
      operationId: generateOperationId('update'),
      expectedRevision: wfRevision,
      type: 'update_workflow',
      payload,
      client: editorClient,
      session: editorSession,
    });
    await submitCommandEnvelope(env);
  };

  const handleAddTaskSubmit = async (e) => {
    e.preventDefault();
    if (!selectedWorkflowId) return;
    const payload = {
      id: taskForm.id.trim(),
      title: taskForm.title.trim(),
      owner_skill: taskForm.owner_skill.trim(),
    };
    if (taskForm.dependencies.length > 0) {
      payload.dependencies = taskForm.dependencies;
    }
    const env = buildEnvelope({
      mode,
      namespace: activeNamespace,
      workflowId: selectedWorkflowId,
      operationId: generateOperationId(mode === 'local' ? 'addstep' : 'addtask'),
      expectedRevision: wfRevision,
      type: mode === 'local' ? 'add_step' : 'add_task',
      payload,
      client: editorClient,
      session: editorSession,
    });
    const ok = await submitCommandEnvelope(env);
    if (ok) {
      setTaskForm({ id: '', title: '', owner_skill: '', dependencies: [] });
    }
  };

  const handleTransitionSubmit = async (e) => {
    e.preventDefault();
    if (!selectedWorkflowId) return;
    if (mode === 'local') {
      const payload = {
        id: transitionForm.task_id,
        status: transitionForm.status || undefined,
        result_summary: transitionForm.result_summary.trim() || undefined,
      };
      Object.keys(payload).forEach((k) => payload[k] === undefined && delete payload[k]);
      const env = buildEnvelope({
        mode,
        namespace: activeNamespace,
        workflowId: selectedWorkflowId,
        operationId: generateOperationId('updstep'),
        expectedRevision: wfRevision,
        type: 'update_step',
        payload,
        client: editorClient,
        session: editorSession,
      });
      await submitCommandEnvelope(env);
      return;
    }

    const payload = {};
    if (transitionForm.task_id) payload.task_id = transitionForm.task_id;
    if (transitionForm.status) payload.status = transitionForm.status;
    if (transitionForm.result_summary.trim()) payload.result_summary = transitionForm.result_summary.trim();
    if (transitionForm.finding_status) payload.finding_status = transitionForm.finding_status;
    if (transitionForm.deferred_reason.trim()) payload.deferred_reason = transitionForm.deferred_reason.trim();
    if (transitionForm.resume_condition.trim()) payload.resume_condition = transitionForm.resume_condition.trim();
    if (transitionForm.evidence_ids.length > 0) payload.evidence_ids = transitionForm.evidence_ids;
    if (transitionForm.next_task_id) payload.next_task_id = transitionForm.next_task_id;
    if (transitionForm.workflow_status) payload.workflow_status = transitionForm.workflow_status;
    if (transitionForm.workflow_result.trim()) payload.workflow_result = transitionForm.workflow_result.trim();
    if (transitionForm.workflow_finding_status) {
      payload.workflow_finding_status = transitionForm.workflow_finding_status;
    }
    if (transitionForm.next_step.trim()) payload.next_step = transitionForm.next_step.trim();
    if (transitionForm.next_owner.trim()) payload.next_owner = transitionForm.next_owner.trim();

    const env = buildEnvelope({
      mode,
      namespace: activeNamespace,
      workflowId: selectedWorkflowId,
      operationId: generateOperationId('trans'),
      expectedRevision: wfRevision,
      type: 'transition',
      payload,
      client: editorClient,
      session: editorSession,
    });
    await submitCommandEnvelope(env);
  };

  const handleDocCommandSubmit = async (e) => {
    e.preventDefault();
    if (!selectedWorkflowId) return;
    const targetDoc = documents.find((d) => d.id === docForm.id.trim());
    if (docForm.action === 'archive' && targetDoc?.required) {
      setCmdBanner({ type: 'error', text: '必要文件不可封存（required_document_archive_forbidden）。' });
      return;
    }
    const payload = {
      id: docForm.id.trim(),
      action: docForm.action,
    };
    if (docForm.action === 'create') {
      if (docForm.name.trim()) payload.name = docForm.name.trim();
      payload.content = docForm.content;
      payload.required = Boolean(docForm.required);
      payload.final = Boolean(docForm.final);
      if (docForm.relation) payload.relation = docForm.relation;
    } else if (docForm.action === 'revise') {
      payload.content = docForm.content;
      payload.final = Boolean(docForm.final);
      if (docForm.relation) payload.relation = docForm.relation;
    } else if (docForm.action === 'rename') {
      payload.name = docForm.name.trim();
    }
    const env = buildEnvelope({
      mode,
      namespace: activeNamespace,
      workflowId: selectedWorkflowId,
      operationId: generateOperationId('doc'),
      expectedRevision: wfRevision,
      type: 'document',
      payload,
      client: editorClient,
      session: editorSession,
    });
    await submitCommandEnvelope(env);
  };

  const handleLogSubmit = async (e) => {
    e.preventDefault();
    if (!selectedWorkflowId) return;
    const text = logFormText.trim();
    if (!text) {
      setCmdBanner({ type: 'error', text: '日誌文字不可為空。' });
      return;
    }
    if (utf8ByteLength(text) > MAX_LOG_BYTES) {
      setCmdBanner({ type: 'error', text: `日誌 UTF-8 大小不可超過 ${MAX_LOG_BYTES} bytes。` });
      return;
    }
    const env = buildEnvelope({
      mode,
      namespace: activeNamespace,
      workflowId: selectedWorkflowId,
      operationId: generateOperationId('log'),
      expectedRevision: wfRevision,
      type: 'log',
      payload: { text },
      client: editorClient,
      session: editorSession,
    });
    const ok = await submitCommandEnvelope(env);
    if (ok) setLogFormText('');
  };

  const handleHandoffSubmit = async (e) => {
    e.preventDefault();
    if (!selectedWorkflowId) return;
    const payload = {
      next_step: handoffForm.next_step.trim(),
      next_owner: handoffForm.next_owner.trim(),
      blockers: parseLinesToNonEmptyArray(handoffForm.blockersText),
      failures: parseLinesToNonEmptyArray(handoffForm.failuresText),
      limitations: parseLinesToNonEmptyArray(handoffForm.limitationsText),
    };
    const env = buildEnvelope({
      mode,
      namespace: activeNamespace,
      workflowId: selectedWorkflowId,
      operationId: generateOperationId('handoff'),
      expectedRevision: wfRevision,
      type: 'handoff',
      payload,
      client: editorClient,
      session: editorSession,
    });
    await submitCommandEnvelope(env);
  };

  const handleEvidenceSubmit = async (e) => {
    e.preventDefault();
    if (!selectedWorkflowId) return;
    let envObj;
    try {
      envObj = JSON.parse(evidenceForm.environmentText || '{}');
      if (!envObj || typeof envObj !== 'object' || Array.isArray(envObj)) {
        throw new Error('environment 必須為 JSON 物件');
      }
    } catch (err) {
      setCmdBanner({ type: 'error', text: `environment JSON 格式錯誤：${err.message}` });
      return;
    }
    const payload = {
      id: evidenceForm.id.trim(),
      command: evidenceForm.command.trim(),
      result: evidenceForm.result.trim(),
      outcome: evidenceForm.outcome,
      environment: envObj,
    };
    if (evidenceForm.source_commit.trim()) {
      payload.source_commit = evidenceForm.source_commit.trim();
    }
    const env = buildEnvelope({
      mode,
      namespace: activeNamespace,
      workflowId: selectedWorkflowId,
      operationId: generateOperationId('ev'),
      expectedRevision: wfRevision,
      type: 'evidence',
      payload,
      client: editorClient,
      session: editorSession,
    });
    const ok = await submitCommandEnvelope(env);
    if (ok) {
      setEvidenceForm({
        id: '',
        command: '',
        result: '',
        outcome: 'passed',
        environmentText: '{}',
        source_commit: '',
      });
    }
  };

  const handleExportDownload = async () => {
    if (!apiBase) return;
    setPortabilityStatus({ loading: true, error: '', info: '' });
    const res = await fetchJsonSafe(buildUrl('/export'), {
      method: 'GET',
      headers: buildHeaders(false),
      credentials: mode === 'human' ? 'same-origin' : 'omit',
    });
    if (!res.ok) {
      setPortabilityStatus({ loading: false, error: `匯出失敗：${res.errorText}`, info: '' });
      return;
    }
    const content = JSON.stringify(res.data, null, 2);
    const stamp = new Date().toISOString().replace(/[:.]/g, '-');
    const nsPart = activeNamespace || 'default';
    triggerFileDownload(`workflow-portable-${mode}-${nsPart}-${stamp}.json`, content, 'application/json;charset=utf-8');
    setPortabilityStatus({
      loading: false,
      error: '',
      info: `已完成匯出下載（不包含任何授權 token，大小 ${utf8ByteLength(content)} bytes）。`,
    });
  };

  const handleImportFileChange = (e) => {
    const file = e.target.files && e.target.files[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      setImportText(String(reader.result || ''));
      setPreflightResult(null);
      setRestoreConfirmed(false);
    };
    reader.readAsText(file);
  };

  const handlePreflight = async () => {
    if (!apiBase) return;
    let parsed;
    try {
      parsed = JSON.parse(importText);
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
      credentials: mode === 'human' ? 'same-origin' : 'omit',
      body: JSON.stringify(parsed),
    });

    if (!res.ok) {
      setPortabilityStatus({ loading: false, error: `Preflight 檢查失敗：${res.errorText}`, info: '' });
      setPreflightResult({ ok: false, data: res.data, error: res.errorText });
      return;
    }
    setPreflightResult({ ok: true, data: res.data, packageObj: parsed });
    setPortabilityStatus({
      loading: false,
      error: '',
      info: 'Preflight 檢查完成（未寫入目標）。請核對內容並勾選確認後再執行還原。',
    });
  };

  const handleRestore = async () => {
    if (!canPlan || !preflightResult?.ok || !restoreConfirmed || !apiBase) return;
    setPortabilityStatus({ loading: true, error: '', info: '' });
    const body = {
      package: preflightResult.packageObj,
      namespace: mode === 'local' ? (restoreNamespace.trim() || 'demo') : (restoreNamespace.trim() || undefined),
    };
    const res = await fetchJsonSafe(buildUrl('/restore'), {
      method: 'POST',
      headers: buildHeaders(true),
      credentials: mode === 'human' ? 'same-origin' : 'omit',
      body: JSON.stringify(body),
    });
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
    fetchWorkflows();
  };

  const docGroups = useMemo(() => {
    const groups = { report: [], structured: [], attachment: [] };
    documents.forEach((d) => {
      if (d.category === 'report') groups.report.push(d);
      else if (d.category === 'structured') groups.structured.push(d);
      else groups.attachment.push(d);
    });
    return groups;
  }, [documents]);

  const parsedStructuredDoc = useMemo(() => {
    if (!docContentState.data || !selectedDoc) return null;
    const rawContent = docContentState.data.content || '';
    if (!rawContent) return null;
    const k = String(selectedDoc.kind || '').toLowerCase();
    const p = String(selectedDoc.path || '').toLowerCase();
    if (k.includes('json') || p.endsWith('.json')) {
      return { format: 'json', ...parseJsonWithDiagnostics(rawContent) };
    }
    if (k.includes('yaml') || p.endsWith('.yaml') || p.endsWith('.yml')) {
      return { format: 'yaml', ...parseYamlWithDiagnostics(rawContent) };
    }
    return null;
  }, [docContentState.data, selectedDoc]);

  const editorByteCount = useMemo(() => {
    try {
      const parsed = JSON.parse(editorPayloadText || '{}');
      const env = buildEnvelope({
        mode,
        namespace: activeNamespace,
        workflowId: editorWorkflowId,
        operationId: editorOperationId,
        expectedRevision: Number(editorExpectedRev || 0),
        type: editorType,
        payload: parsed,
        client: editorClient,
        session: editorSession,
      });
      return utf8ByteLength(JSON.stringify(env));
    } catch {
      return utf8ByteLength(editorPayloadText || '');
    }
  }, [
    mode,
    activeNamespace,
    editorWorkflowId,
    editorOperationId,
    editorExpectedRev,
    editorType,
    editorPayloadText,
    editorClient,
    editorSession,
  ]);

  const completedTaskIds = useMemo(() => {
    const set = new Set();
    tasks.forEach((t) => {
      const st = String(t.status || '').toLowerCase();
      if (st === 'completed' || st === 'done') set.add(String(t.id));
    });
    return set;
  }, [tasks]);

  const eligibleNextTasks = useMemo(() => {
    return tasks.filter((t) => {
      const st = String(t.status || '').toLowerCase();
      if (st !== 'pending' && st !== 'deferred') return false;
      const deps = Array.isArray(t.dependencies) ? t.dependencies : [];
      return deps.every((dep) => completedTaskIds.has(String(dep)));
    });
  }, [tasks, completedTaskIds]);

  const docSelectedForForm = useMemo(
    () => documents.find((d) => d.id === docForm.id.trim()) || null,
    [documents, docForm.id]
  );

  if (!productId) {
    return (
      <section style={S.root} aria-label="工作紀錄">
        <div role="alert" style={S.alertErr}>
          缺少產品資訊（product.id），無法載入工作紀錄。
        </div>
      </section>
    );
  }

  const commandList = mode === 'local' ? LOCAL_COMMANDS : HUMAN_COMMANDS;
  const maxCmdBytes = mode === 'local' ? MAX_COMMAND_BYTES_LOCAL : MAX_COMMAND_BYTES_HUMAN;
  const pageIndex = Math.floor(offset / PAGE_LIMIT) + 1;
  const totalPages = Math.max(1, Math.ceil(totalWorkflows / PAGE_LIMIT));

  return (
    <section className="work-records" style={S.root} aria-label={`工作紀錄 - ${productName}`}>
      <header style={S.header}>
        <div>
          <h2 style={{ margin: 0, fontSize: '18px' }}>
            工作紀錄（{productName}）
          </h2>
          {!canPlan && <div style={S.muted}>唯讀</div>}
        </div>

        <div style={S.row} role="group" aria-label="紀錄模式切換">
          <button
            type="button"
            style={mode === 'human' ? S.btnPrimary : S.btn}
            aria-pressed={mode === 'human'}
            onClick={() => setMode('human')}
          >
            人工紀錄
          </button>
          <button
            type="button"
            style={mode === 'local' ? S.btnPrimary : S.btn}
            aria-pressed={mode === 'local'}
            onClick={() => setMode('local')}
          >
            本機可攜紀錄
          </button>
          <button
            type="button"
            style={activeToolPanel === 'create' ? S.btnPrimary : S.btn}
            disabled={!canPlan}
            onClick={() => setActiveToolPanel((p) => (p === 'create' ? 'none' : 'create'))}
          >
            建立工作流
          </button>
          <button
            type="button"
            style={activeToolPanel === 'command' ? S.btnPrimary : S.btn}
            onClick={() => setActiveToolPanel((p) => (p === 'command' ? 'none' : 'command'))}
          >
            進階命令編輯器
          </button>
          {mode === 'local' && (
            <button type="button" style={activeToolPanel === 'portability' ? S.btnPrimary : S.btn}
              onClick={() => setActiveToolPanel(p => p === 'portability' ? 'none' : 'portability')}>
              匯出與還原
            </button>
          )}
        </div>
      </header>

      {mode === 'local' && <div style={{ ...S.subCard, marginBottom: '12px' }}>
          <div style={S.row}>
            <label style={S.label} htmlFor="wr-local-ns">
              Namespace（預設 demo）
              <input
                id="wr-local-ns"
                style={S.input}
                value={localNamespace}
                onChange={(e) => {
                  setLocalNamespace(e.target.value);
                  setOffset(0);
                }}
                placeholder="demo"
              />
            </label>
            <label style={{ ...S.label, flex: '1 1 260px' }} htmlFor="wr-local-token">
              Bearer Token（僅存於頁面記憶體，絕不寫入瀏覽器儲存或匯出檔）
              <div style={S.row}>
                <input
                  id="wr-local-token"
                  type={showToken ? 'text' : 'password'}
                  autoComplete="off"
                  spellCheck={false}
                  style={{ ...S.input, flex: 1 }}
                  value={localToken}
                  onChange={(e) => setLocalToken(e.target.value)}
                  placeholder="輸入本機授權 token"
                />
                <button
                  type="button"
                  style={S.btn}
                  onClick={() => setShowToken((v) => !v)}
                >
                  {showToken ? '隱藏' : '顯示'}
                </button>
                <button
                  type="button"
                  style={S.btn}
                  onClick={() => setLocalToken('')}
                >
                  清除
                </button>
              </div>
            </label>
            <button type="button" style={S.btn} onClick={fetchWorkflows}>
              套用並重新整理
            </button>
          </div>
      </div>}

      {pendingCmd && pendingCmd.uncertain ? (
        <div role="alert" style={{ ...S.alertWarn, marginBottom: '12px' }}>
          <div style={{ fontWeight: 700, marginBottom: '4px' }}>
            有一筆命令尚未確認
          </div>
          <div style={{ fontSize: '12px', marginBottom: '8px' }}>
            命令：<code>{pendingCmd.envelope.type}</code> ｜ workflow：<code>{pendingCmd.envelope.workflow_id}</code> ｜
            operation_id：<code>{pendingCmd.envelope.operation_id}</code> ｜ expected_revision：
            <code>{pendingCmd.envelope.expected_revision}</code> ｜ 已嘗試：{pendingCmd.attempts} 次
            {pendingCmd.lastError ? ` ｜ 最後狀態：${pendingCmd.lastError}` : ''}
          </div>
          <div style={S.row}>
            <button
              type="button"
              style={S.btnPrimary}
              disabled={cmdSubmitting || !canPlan}
              onClick={() => submitCommandEnvelope(pendingCmd.envelope, { isRetry: true })}
            >
              {cmdSubmitting ? '核對中…' : '重試核對原命令'}
            </button>
            <button
              type="button"
              style={S.btn}
              onClick={() => {
                setReceiptLookupId(pendingCmd.envelope.operation_id);
                setActiveToolPanel('command');
              }}
            >
              檢視原命令與回執查詢
            </button>
          </div>
        </div>
      ) : null}

      {casConflict ? (
        <div role="alert" style={{ ...S.alertErr, marginBottom: '12px' }}>
          <div style={{ fontWeight: 700, marginBottom: '4px' }}>
            偵測到 CAS 版本衝突（revision_conflict）
          </div>
          <div style={{ marginBottom: '8px' }}>
            提交時的 expected_revision 為 <code>{casConflict.expectedRevision}</code>，與伺服器最新版本不符。
            系統不會自動遞增 revision 重播；您的表單內容已保留，請先重新讀取最新工作紀錄核對差異。
          </div>
          <div style={S.row}>
            <button
              type="button"
              style={S.btnPrimary}
              onClick={() => {
                fetchWorkflows();
                if (casConflict.workflowId) {
                  setSelectedWorkflowId(casConflict.workflowId);
                  fetchWorkflowContext(casConflict.workflowId);
                }
                setCasConflict(null);
              }}
            >
              重新讀取核對最新狀態
            </button>
            <button type="button" style={S.btn} onClick={() => setCasConflict(null)}>
              關閉提示
            </button>
          </div>
        </div>
      ) : null}

      {cmdBanner ? (
        <div
          role={cmdBanner.type === 'error' || cmdBanner.type === 'warn' ? 'alert' : 'status'}
          aria-live="polite"
          style={{
            ...(cmdBanner.type === 'ok'
              ? S.alertOk
              : cmdBanner.type === 'warn'
                ? S.alertWarn
                : S.alertErr),
            marginBottom: '12px',
          }}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: '8px' }}>
            <span>{cmdBanner.text}</span>
            <button type="button" style={S.btn} onClick={() => setCmdBanner(null)}>
              關閉
            </button>
          </div>
        </div>
      ) : null}

      {lastReceipt ? (
        <div style={{ ...S.subCard, marginBottom: '12px' }} aria-live="polite">
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <strong style={{ fontSize: '12px' }}>最近一次成功回執（Receipt）</strong>
            <button type="button" style={S.btn} onClick={() => setLastReceipt(null)}>
              隱藏
            </button>
          </div>
          <div style={{ fontSize: '12px', marginTop: '4px' }}>
            operation_id：<code>{lastReceipt.operation_id || '—'}</code> ｜ workflow_id：
            <code>{lastReceipt.workflow_id || '—'}</code> ｜ revision：
            <code>{lastReceipt.revision ?? '—'}</code> ｜ principal：
            <code>{lastReceipt.principal || '—'}</code> ｜ payload_hash：
            <code>{lastReceipt.payload_hash || '—'}</code>
          </div>
        </div>
      ) : null}

      {activeToolPanel === 'create' ? (
        <div style={{ ...S.card, marginBottom: '12px' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '8px' }}>
            <h3 style={{ margin: 0, fontSize: '15px' }}>建立工作流</h3>
            <button type="button" style={S.btn} onClick={() => setActiveToolPanel('none')}>
              關閉
            </button>
          </div>
          <form onSubmit={handleCreateWorkflowSubmit} style={S.col}>
            <div style={S.row}>
              <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-cw-id">
                Workflow ID *
                <input
                  id="wr-cw-id"
                  required
                  style={S.input}
                  value={createForm.workflow_id}
                  onChange={(e) => setCreateForm({ ...createForm, workflow_id: e.target.value })}
                  placeholder="例如 wf-2026-01"
                />
              </label>
              <label style={{ ...S.label, flex: '2 1 240px' }} htmlFor="wr-cw-title">
                標題（title）*
                <input
                  id="wr-cw-title"
                  required
                  style={S.input}
                  value={createForm.title}
                  onChange={(e) => setCreateForm({ ...createForm, title: e.target.value })}
                />
              </label>
              <label style={{ ...S.label, flex: '1 1 150px' }} htmlFor="wr-cw-kind">
                類型（workflow_kind）*
                <input
                  id="wr-cw-kind"
                  required
                  style={S.input}
                  value={createForm.workflow_kind}
                  onChange={(e) => setCreateForm({ ...createForm, workflow_kind: e.target.value })}
                />
              </label>
            </div>
            <label style={S.label} htmlFor="wr-cw-goal">
              目標（goal）*
              <textarea
                id="wr-cw-goal"
                required
                rows={2}
                style={S.textarea}
                value={createForm.goal}
                onChange={(e) => setCreateForm({ ...createForm, goal: e.target.value })}
              />
            </label>
            <div style={S.row}>
              <label style={{ ...S.label, flex: '1 1 160px' }} htmlFor="wr-cw-owner">
                負責技能（owner_skill）*
                <input
                  id="wr-cw-owner"
                  required
                  style={S.input}
                  value={createForm.owner_skill}
                  onChange={(e) => setCreateForm({ ...createForm, owner_skill: e.target.value })}
                />
              </label>
              <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-cw-scope">
                授權範圍（authorized_scope）*
                <input
                  id="wr-cw-scope"
                  required
                  style={S.input}
                  value={createForm.authorized_scope}
                  onChange={(e) => setCreateForm({ ...createForm, authorized_scope: e.target.value })}
                />
              </label>
              <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-cw-next">
                下一步（next_step）*
                <input
                  id="wr-cw-next"
                  required
                  style={S.input}
                  value={createForm.next_step}
                  onChange={(e) => setCreateForm({ ...createForm, next_step: e.target.value })}
                />
              </label>
              <label style={{ ...S.label, flex: '1 1 160px' }} htmlFor="wr-cw-nextowner">
                下一步負責人（next_owner）*
                <input
                  id="wr-cw-nextowner"
                  required
                  style={S.input}
                  value={createForm.next_owner}
                  onChange={(e) => setCreateForm({ ...createForm, next_owner: e.target.value })}
                />
              </label>
            </div>
            <div style={S.row}>
              <button
                type="submit"
                style={{ ...S.btnPrimary, ...(cmdSubmitting || !canPlan ? S.btnDisabled : {}) }}
                disabled={cmdSubmitting || !canPlan}
              >
                {cmdSubmitting ? '提交中…' : '提交建立工作流'}
              </button>
              <button
                type="button"
                style={S.btn}
                onClick={() =>
                  loadIntoCommandEditor(
                    'create_workflow',
                    {
                      title: createForm.title,
                      goal: createForm.goal,
                      workflow_kind: createForm.workflow_kind,
                      owner_skill: createForm.owner_skill,
                      authorized_scope: createForm.authorized_scope,
                      next_step: createForm.next_step,
                      next_owner: createForm.next_owner,
                    },
                    createForm.workflow_id,
                    0
                  )
                }
              >
                帶入進階編輯器（填寫 source / work_items / extensions）
              </button>
            </div>
          </form>
        </div>
      ) : null}

      {activeToolPanel === 'command' ? (
        <div style={{ ...S.card, marginBottom: '12px' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '8px' }}>
            <h3 style={{ margin: 0, fontSize: '15px' }}>
              進階命令編輯器
            </h3>
            <button type="button" style={S.btn} onClick={() => setActiveToolPanel('none')}>
              關閉
            </button>
          </div>

          <div style={{ ...S.subCard, marginBottom: '10px' }}>
            <div style={{ fontSize: '12px', fontWeight: 600, marginBottom: '6px' }}>
              套用命令範例範本（點擊覆寫 payload 編輯區）：
            </div>
            <div style={S.row}>
              {commandList.map((cmdName) => (
                <button
                  key={cmdName}
                  type="button"
                  style={editorType === cmdName ? S.btnPrimary : S.btn}
                  onClick={() => {
                    setEditorType(cmdName);
                    setEditorPayloadText(
                      JSON.stringify(getCommandTemplate(mode, cmdName, workflow), null, 2)
                    );
                    if (cmdName === 'create_workflow') {
                      setEditorExpectedRev('0');
                    } else if (selectedWorkflowId) {
                      setEditorWorkflowId(selectedWorkflowId);
                      setEditorExpectedRev(String(wfRevision));
                    }
                    setEditorOperationId(generateOperationId(cmdName));
                  }}
                >
                  {cmdName}
                </button>
              ))}
            </div>
          </div>

          <form onSubmit={handleEditorSubmit} style={S.col}>
            <div style={S.row}>
              <label style={{ ...S.label, flex: '1 1 160px' }} htmlFor="wr-ed-type">
                命令類型（type）
                <select
                  id="wr-ed-type"
                  style={S.input}
                  value={editorType}
                  onChange={(e) => setEditorType(e.target.value)}
                >
                  {commandList.map((c) => (
                    <option key={c} value={c}>
                      {c}
                    </option>
                  ))}
                </select>
              </label>

              <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-ed-wfid">
                workflow_id
                <div style={S.row}>
                  <input
                    id="wr-ed-wfid"
                    style={{ ...S.input, flex: 1 }}
                    value={editorWorkflowId}
                    onChange={(e) => setEditorWorkflowId(e.target.value)}
                    placeholder="workflow ID"
                  />
                  {selectedWorkflowId ? (
                    <button
                      type="button"
                      style={S.btn}
                      onClick={() => setEditorWorkflowId(selectedWorkflowId)}
                    >
                      帶入目前
                    </button>
                  ) : null}
                </div>
              </label>

              <label style={{ ...S.label, flex: '1 1 140px' }} htmlFor="wr-ed-rev">
                expected_revision
                <div style={S.row}>
                  <input
                    id="wr-ed-rev"
                    type="number"
                    min="0"
                    step="1"
                    style={{ ...S.input, width: '90px', minWidth: '70px' }}
                    value={editorExpectedRev}
                    onChange={(e) => setEditorExpectedRev(e.target.value)}
                  />
                  {selectedWorkflowId ? (
                    <button
                      type="button"
                      style={S.btn}
                      onClick={() => setEditorExpectedRev(String(wfRevision))}
                    >
                      目前 ({wfRevision})
                    </button>
                  ) : null}
                </div>
              </label>
            </div>

            <div style={S.row}>
              <label style={{ ...S.label, flex: '2 1 280px' }} htmlFor="wr-ed-opid">
                operation_id（不同寫入請更換 ID；相同重試保留原 ID，上限 {MAX_OPERATION_ID_LEN} 字元）
                <div style={S.row}>
                  <input
                    id="wr-ed-opid"
                    maxLength={MAX_OPERATION_ID_LEN}
                    style={{ ...S.input, flex: 1 }}
                    value={editorOperationId}
                    onChange={(e) => setEditorOperationId(e.target.value)}
                  />
                  <button
                    type="button"
                    style={S.btn}
                    onClick={() => setEditorOperationId(generateOperationId(editorType))}
                  >
                    產生新 ID
                  </button>
                </div>
              </label>

              {mode === 'local' ? (
                <>
                  <label style={{ ...S.label, flex: '1 1 140px' }} htmlFor="wr-ed-client">
                    client（選填自報標籤）
                    <input
                      id="wr-ed-client"
                      style={S.input}
                      value={editorClient}
                      onChange={(e) => setEditorClient(e.target.value)}
                      placeholder="unknown"
                    />
                  </label>
                  <label style={{ ...S.label, flex: '1 1 140px' }} htmlFor="wr-ed-session">
                    session（選填自報標籤）
                    <input
                      id="wr-ed-session"
                      style={S.input}
                      value={editorSession}
                      onChange={(e) => setEditorSession(e.target.value)}
                      placeholder="unknown"
                    />
                  </label>
                </>
              ) : null}
            </div>

            <label style={S.label} htmlFor="wr-ed-payload">
              Payload JSON（整體命令預估 UTF-8：{editorByteCount.toLocaleString()} / {maxCmdBytes.toLocaleString()} bytes）
              <textarea
                id="wr-ed-payload"
                rows={10}
                style={S.textarea}
                value={editorPayloadText}
                onChange={(e) => setEditorPayloadText(e.target.value)}
              />
            </label>

            <div style={S.row}>
              <button
                type="submit"
                style={{ ...S.btnPrimary, ...(cmdSubmitting || !canPlan ? S.btnDisabled : {}) }}
                disabled={cmdSubmitting || !canPlan}
              >
                {cmdSubmitting ? '提交中…' : '提交命令'}
              </button>
              <span style={S.muted}>
                提交前會自動核對欄位並保存完整待確認命令至 sessionStorage（不含 token）。
              </span>
            </div>
          </form>

          <hr style={{ border: 'none', borderTop: '1px solid #e2e8f0', margin: '12px 0' }} />

          <form onSubmit={handleLookupReceipt} style={S.row}>
            <label style={{ ...S.label, flex: '1 1 260px' }} htmlFor="wr-op-lookup">
              查詢操作回執（GET /operations/{'{id}'}）
              <input
                id="wr-op-lookup"
                style={S.input}
                value={receiptLookupId}
                onChange={(e) => setReceiptLookupId(e.target.value)}
                placeholder="輸入 operation_id"
              />
            </label>
            <button type="submit" style={S.btn} disabled={receiptLookupLoading}>
              {receiptLookupLoading ? '查詢中…' : '查詢回執'}
            </button>
          </form>
          {receiptLookupResult ? (
            <div style={{ marginTop: '8px' }}>
              {receiptLookupResult.ok ? (
                <pre style={S.pre}>{JSON.stringify(receiptLookupResult.data, null, 2)}</pre>
              ) : (
                <div role="alert" style={S.alertWarn}>
                  查詢結果（HTTP {receiptLookupResult.status}）：{receiptLookupResult.errorText}
                </div>
              )}
            </div>
          ) : null}
        </div>
      ) : null}

      {mode === 'local' && activeToolPanel === 'portability' ? (
        <div style={{ ...S.card, marginBottom: '12px' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '8px' }}>
            <h3 style={{ margin: 0, fontSize: '15px' }}>可攜套件匯出與還原（Export / Preflight / Restore）</h3>
            <button type="button" style={S.btn} onClick={() => setActiveToolPanel('none')}>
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
                    type="file"
                    accept="application/json,.json"
                    onChange={handleImportFileChange}
                  />
                </label>
                <label style={S.label} htmlFor="wr-restore-ns">
                  還原目標 Namespace{mode === 'local' ? '（必填）' : '（選填）'}
                  <input
                    id="wr-restore-ns"
                    style={S.input}
                    value={restoreNamespace}
                    onChange={(e) => setRestoreNamespace(e.target.value)}
                    placeholder={mode === 'local' ? 'demo' : '留空使用預設'}
                  />
                </label>
              </div>
              <label style={S.label} htmlFor="wr-import-json">
                套件 JSON 內容
                <textarea
                  id="wr-import-json"
                  rows={5}
                  style={S.textarea}
                  value={importText}
                  onChange={(e) => {
                    setImportText(e.target.value);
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
      ) : null}

      <div className="record-layout">
        <aside style={S.card} aria-label="工作流列表">
          <div style={S.col}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <h3 style={{ margin: 0, fontSize: '15px' }}>工作紀錄列表</h3>
              <button type="button" style={S.btn} onClick={fetchWorkflows} disabled={listLoading}>
                {listLoading ? '載入中…' : '重新整理'}
              </button>
            </div>

            <label style={S.label} htmlFor="wr-search-q">
              搜尋關鍵字
              <input
                id="wr-search-q"
                style={S.input}
                value={queryText}
                onChange={(e) => {
                  setQueryText(e.target.value);
                  setOffset(0);
                }}
                placeholder="ID、標題、技能或目標…"
              />
            </label>

            <label style={S.label} htmlFor="wr-filter-status">
              狀態篩選
              <select
                id="wr-filter-status"
                style={S.input}
                value={statusFilter}
                onChange={(e) => {
                  setStatusFilter(e.target.value);
                  setOffset(0);
                }}
              >
                <option value="">全部狀態</option>
                <option value="pending">待處理 (pending)</option>
                <option value="planned">已規劃 (planned)</option>
                <option value="in_progress">進行中 (in_progress)</option>
                <option value="active">進行中 (active)</option>
                <option value="deferred">已延期 (deferred)</option>
                <option value="completed">已完成 (completed)</option>
                <option value="closed">已結案 (closed)</option>
                <option value="done">歷史完成 (done)</option>
              </select>
            </label>

            {mode === 'local' ? (
              <label style={S.label} htmlFor="wr-filter-extlink">
                外部連結完全比對（external_link）
                <input
                  id="wr-filter-extlink"
                  style={S.input}
                  value={externalLinkFilter}
                  onChange={(e) => {
                    setExternalLinkFilter(e.target.value);
                    setOffset(0);
                  }}
                  placeholder="選填完整 URL"
                />
              </label>
            ) : null}

            {listError ? (
              <div role="alert" style={S.alertErr}>
                {listError}
              </div>
            ) : null}

            <div aria-busy={listLoading} style={S.col}>
              {listLoading && workflows.length === 0 ? (
                <div role="status" aria-live="polite" style={S.muted}>
                  正在載入工作紀錄…
                </div>
              ) : null}

              {!listLoading && workflows.length === 0 && !listError ? (
                <div style={S.alertInfo}>
                  查無符合條件的工作紀錄。可調整篩選條件、切換模式或建立新的工作流。
                </div>
              ) : null}

              {workflows.map((wf) => {
                const id = getWorkflowId(wf);
                const st = summarizeWorkflowStats(wf);
                const selected = id === selectedWorkflowId;
                return (
                  <button
                    key={id}
                    type="button"
                    aria-current={selected ? 'true' : undefined}
                    style={{ ...S.listItem, ...(selected ? S.listItemActive : {}) }}
                    onClick={() => setSelectedWorkflowId(id)}
                  >
                    <div style={{ display: 'flex', justifyContent: 'space-between', gap: '6px', width: '100%' }}>
                      <strong style={{ fontSize: '13px', wordBreak: 'break-all' }}>{wf.title || id}</strong>
                      <span style={{ ...S.badge, ...S.badgeInfo }}>{mode}</span>
                    </div>
                    <div style={S.row}>
                      <span style={S.badge}>
                        {st.mappedStatus}（原始：{st.rawStatus}）
                      </span>
                      {st.hasHistoricalDone ? (
                        <span style={{ ...S.badge, ...S.badgeWarn }}>歷史狀態 done</span>
                      ) : null}
                      {isSourceSnapshot(wf, null) ? (
                        <span style={{ ...S.badge, ...S.badgeWarn }}>來源快照唯讀</span>
                      ) : null}
                    </div>
                    <div style={S.muted}>
                      ID：<code>{id}</code> ｜ kind：{wf.workflow_kind || '—'} ｜ owner：{wf.owner_skill || '—'}
                    </div>
                    <div style={S.muted}>
                      任務完成：{st.completedTasks}/{st.totalTasks}
                      {st.hasUnparsedTasks ? '（僅計已辨識任務）' : ''} ｜ 文件數：{st.docCount}
                    </div>
                  </button>
                );
              })}
            </div>

            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', paddingTop: '6px' }}>
              <span style={S.muted}>
                共 {totalWorkflows} 筆（第 {pageIndex}/{totalPages} 頁，每頁 {PAGE_LIMIT} 筆）
              </span>
              <div style={S.row}>
                <button
                  type="button"
                  style={S.btn}
                  disabled={offset === 0 || listLoading}
                  onClick={() => setOffset((v) => Math.max(0, v - PAGE_LIMIT))}
                >
                  上一頁
                </button>
                <button
                  type="button"
                  style={S.btn}
                  disabled={offset + PAGE_LIMIT >= totalWorkflows || listLoading}
                  onClick={() => setOffset((v) => v + PAGE_LIMIT)}
                >
                  下一頁
                </button>
              </div>
            </div>
          </div>
        </aside>

        <main style={S.card} aria-label="工作流詳細內容">
          {!selectedWorkflowId ? (
            <div style={S.alertInfo}>
              請從左側列表選取一筆工作紀錄以檢視概覽、任務、文件、日誌、交接與證據。
            </div>
          ) : (
            <div aria-busy={detailLoading}>
              {detailLoading ? (
                <div role="status" aria-live="polite" style={{ ...S.muted, marginBottom: '8px' }}>
                  正在載入工作流上下文…
                </div>
              ) : null}

              {detailError ? (
                <div role="alert" style={{ ...S.alertErr, marginBottom: '8px' }}>
                  載入工作流上下文失敗：{detailError}
                </div>
              ) : null}

              {workflow ? (
                <>
                  <div style={{ marginBottom: '10px' }}>
                    <div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: '8px' }}>
                      <div>
                        <h3 style={{ margin: 0, fontSize: '17px' }}>{workflow.title || selectedWorkflowId}</h3>
                        <div style={S.muted}>
                          ID：<code>{selectedWorkflowId}</code> ｜ Revision：<code>{wfRevision}</code> ｜ Phase：
                          <code>{workflow.phase || '—'}</code> ｜ 模式：<code>{mode}</code>
                        </div>
                      </div>
                      <div style={S.row}>
                        <span style={{ ...S.badge, ...S.badgeInfo }}>
                          {wfStats.mappedStatus}（原始：{wfStats.rawStatus}）
                        </span>
                        {wfStats.hasHistoricalDone ? (
                          <span style={{ ...S.badge, ...S.badgeWarn }}>含歷史狀態 done</span>
                        ) : null}
                        <button
                          type="button"
                          style={S.btn}
                          onClick={() => fetchWorkflowContext(selectedWorkflowId)}
                        >
                          重新整理
                        </button>
                      </div>
                    </div>

                    {readOnlySnapshot ? (
                      <div style={{ ...S.alertWarn, marginTop: '8px' }}>
                        此項目為來源快照，僅提供唯讀檢視；不可直接修改快照內容。
                      </div>
                    ) : null}

                    {contextData && contextData.complete === false ? (
                      <div style={{ ...S.alertWarn, marginTop: '8px' }}>
                        伺服器標示 <code>complete: false</code>，目前呈現的上下文可能為回退摘要或不完整。
                      </div>
                    ) : null}

                    <div style={{ ...S.muted, marginTop: '6px' }}>
                      提醒：來源宣告的 model/effort 不代表可信 Agent；來源完成狀態不代表 Issue、PR、發布或產品驗收完成。
                    </div>
                  </div>

                  <div role="tablist" aria-label="工作紀錄分頁" style={S.tabBar}>
                    {TABS.map((t) => (
                      <button
                        key={t.id}
                        type="button"
                        role="tab"
                        id={`wr-tab-${t.id}`}
                        aria-selected={activeTab === t.id}
                        aria-controls={`wr-panel-${t.id}`}
                        style={activeTab === t.id ? S.tabActive : S.tabIdle}
                        onClick={() => setActiveTab(t.id)}
                      >
                        {t.label}
                        {t.id === 'tasks' ? ` (${wfStats.completedTasks}/${wfStats.totalTasks})` : ''}
                        {t.id === 'documents' ? ` (${documents.length})` : ''}
                        {t.id === 'logs' ? ` (${logs.length})` : ''}
                        {t.id === 'evidence' ? ` (${evidences.length})` : ''}
                      </button>
                    ))}
                  </div>

                  {activeTab === 'overview' ? (
                    <div role="tabpanel" id="wr-panel-overview" aria-labelledby="wr-tab-overview" style={S.col}>
                      <div style={S.subCard}>
                        <div><strong>目標（goal）：</strong>{workflow.goal || '—'}</div>
                        <div><strong>類型（workflow_kind）：</strong>{workflow.workflow_kind || '—'}</div>
                        <div><strong>負責技能（owner_skill）：</strong>{workflow.owner_skill || '—'}</div>
                        <div><strong>授權範圍（authorized_scope）：</strong>{workflow.authorized_scope || '—'}</div>
                        <div><strong>下一步（next_step）：</strong>{workflow.next_step || '—'}</div>
                        <div><strong>下一步負責人（next_owner）：</strong>{workflow.next_owner || '—'}</div>
                        {workflow.result_summary || workflow.workflow_result ? (
                          <div>
                            <strong>完成摘要：</strong>
                            {workflow.result_summary || workflow.workflow_result}
                          </div>
                        ) : null}
                        {workflow.finding_status || workflow.workflow_finding_status ? (
                          <div>
                            <strong>檢核結論（finding_status）：</strong>
                            {workflow.finding_status || workflow.workflow_finding_status}
                          </div>
                        ) : null}
                        {workflow.deferred_reason ? (
                          <div>
                            <strong>延期理由：</strong>{workflow.deferred_reason} ｜
                            <strong>恢復條件：</strong>{workflow.resume_condition || '—'}
                          </div>
                        ) : null}
                      </div>

                      {missingRequiredDocs.length > 0 ? (
                        <div style={S.alertWarn}>
                          缺少必要文件（required_documents）：{missingRequiredDocs.join('、')}
                        </div>
                      ) : null}

                      {workflow.source && typeof workflow.source === 'object' ? (
                        <div style={S.subCard}>
                          <strong style={{ fontSize: '13px' }}>來源資訊與原文連結</strong>
                          <div style={{ fontSize: '12px', marginTop: '4px' }}>
                            {['entrypoint', 'locator', 'task_url', 'repo_url', 'commit'].map((field) => {
                              const rawVal = workflow.source[field];
                              if (!rawVal) return null;
                              const safeUrl = sanitizeSafeExternalUrl(rawVal);
                              return (
                                <div key={field}>
                                  <code>{field}</code>：
                                  {safeUrl ? (
                                    <a href={safeUrl} target="_blank" rel="noopener noreferrer">
                                      {safeUrl}
                                    </a>
                                  ) : (
                                    <span>{String(rawVal)}</span>
                                  )}
                                </div>
                              );
                            })}
                          </div>
                        </div>
                      ) : null}

                      {canMutate ? (
                        <form onSubmit={handleUpdateWorkflowSubmit} style={{ ...S.subCard, ...S.col }}>
                          <strong style={{ fontSize: '13px' }}>
                            更新工作流中繼資料（update_workflow，不可直接覆寫 status）
                          </strong>
                          <div style={S.row}>
                            <label style={{ ...S.label, flex: '1 1 200px' }} htmlFor="wr-up-title">
                              標題
                              <input
                                id="wr-up-title"
                                style={S.input}
                                value={updateForm.title}
                                onChange={(e) => setUpdateForm({ ...updateForm, title: e.target.value })}
                              />
                            </label>
                            <label style={{ ...S.label, flex: '1 1 150px' }} htmlFor="wr-up-kind">
                              workflow_kind
                              <input
                                id="wr-up-kind"
                                style={S.input}
                                value={updateForm.workflow_kind}
                                onChange={(e) => setUpdateForm({ ...updateForm, workflow_kind: e.target.value })}
                              />
                            </label>
                            <label style={{ ...S.label, flex: '1 1 150px' }} htmlFor="wr-up-owner">
                              owner_skill
                              <input
                                id="wr-up-owner"
                                style={S.input}
                                value={updateForm.owner_skill}
                                onChange={(e) => setUpdateForm({ ...updateForm, owner_skill: e.target.value })}
                              />
                            </label>
                          </div>
                          <label style={S.label} htmlFor="wr-up-goal">
                            目標
                            <textarea
                              id="wr-up-goal"
                              rows={2}
                              style={S.textarea}
                              value={updateForm.goal}
                              onChange={(e) => setUpdateForm({ ...updateForm, goal: e.target.value })}
                            />
                          </label>
                          <div style={S.row}>
                            <label style={{ ...S.label, flex: '1 1 160px' }} htmlFor="wr-up-scope">
                              authorized_scope
                              <input
                                id="wr-up-scope"
                                style={S.input}
                                value={updateForm.authorized_scope}
                                onChange={(e) => setUpdateForm({ ...updateForm, authorized_scope: e.target.value })}
                              />
                            </label>
                            <label style={{ ...S.label, flex: '1 1 160px' }} htmlFor="wr-up-next">
                              next_step
                              <input
                                id="wr-up-next"
                                style={S.input}
                                value={updateForm.next_step}
                                onChange={(e) => setUpdateForm({ ...updateForm, next_step: e.target.value })}
                              />
                            </label>
                            <label style={{ ...S.label, flex: '1 1 160px' }} htmlFor="wr-up-nextowner">
                              next_owner
                              <input
                                id="wr-up-nextowner"
                                style={S.input}
                                value={updateForm.next_owner}
                                onChange={(e) => setUpdateForm({ ...updateForm, next_owner: e.target.value })}
                              />
                            </label>
                          </div>
                          <div style={S.row}>
                            <button type="submit" style={S.btnPrimary} disabled={cmdSubmitting}>
                              儲存中繼資料
                            </button>
                            <button
                              type="button"
                              style={S.btn}
                              onClick={() => loadIntoCommandEditor('update_workflow', updateForm)}
                            >
                              帶入進階編輯器
                            </button>
                          </div>
                        </form>
                      ) : null}
                    </div>
                  ) : null}

                  {activeTab === 'tasks' ? (
                    <div role="tabpanel" id="wr-panel-tasks" aria-labelledby="wr-tab-tasks" style={S.col}>
                      <div style={S.row}>
                        <span style={S.badge}>
                          完成進度：{wfStats.completedTasks} / {wfStats.totalTasks}
                        </span>
                        {wfStats.hasHistoricalDone ? (
                          <span style={{ ...S.badge, ...S.badgeWarn }}>done 計入顯示完成數並保留歷史狀態標示</span>
                        ) : null}
                        {wfStats.hasUnparsedTasks ? (
                          <span style={{ ...S.badge, ...S.badgeWarn }}>
                            含 {wfStats.unparsedCount} 筆未辨識任務，統計僅計已辨識任務
                          </span>
                        ) : null}
                      </div>

                      {tasks.length === 0 ? (
                        <div style={S.alertInfo}>目前尚未建立任務。</div>
                      ) : (
                        <div style={S.col}>
                          {tasks.map((t) => {
                            const tid = String(t.id || '');
                            const rawSt = String(t.status || 'pending');
                            const taskLink = sanitizeSafeExternalUrl(t.source_url || t.locator || t.link);
                            return (
                              <div key={tid} style={S.subCard}>
                                <div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: '6px' }}>
                                  <strong>
                                    <code>{tid}</code> — {t.title || '（未命名任務）'}
                                  </strong>
                                  <div style={S.row}>
                                    <span style={{ ...S.badge, ...S.badgeInfo }}>
                                      {mapStatusLabel(rawSt)}（原始：{rawSt}）
                                    </span>
                                    {isHistoricalDone(rawSt) ? (
                                      <span style={{ ...S.badge, ...S.badgeWarn }}>歷史狀態</span>
                                    ) : null}
                                  </div>
                                </div>
                                <div style={S.muted}>
                                  owner_skill：{t.owner_skill || '—'} ｜ 依賴：
                                  {Array.isArray(t.dependencies) && t.dependencies.length > 0
                                    ? t.dependencies.join(', ')
                                    : '無'}{' '}
                                  ｜ 證據：
                                  {Array.isArray(t.evidence_ids) && t.evidence_ids.length > 0
                                    ? t.evidence_ids.join(', ')
                                    : '無'}
                                </div>
                                <div style={S.muted}>
                                  model / effort：
                                  {mode === 'human'
                                    ? '不適用'
                                    : `${t.model || '未宣告'} / ${t.effort || '未宣告'}（來源自報，不代表可信 Agent）`}
                                </div>
                                {t.result_summary ? (
                                  <div style={{ fontSize: '12px', marginTop: '4px' }}>
                                    <strong>結果摘要：</strong>{t.result_summary}
                                    {t.finding_status ? `（finding_status：${t.finding_status}）` : ''}
                                  </div>
                                ) : null}
                                {t.deferred_reason || t.resume_condition ? (
                                  <div style={{ fontSize: '12px', marginTop: '4px' }}>
                                    <strong>延期理由：</strong>{t.deferred_reason || '—'} ｜{' '}
                                    <strong>恢復條件：</strong>{t.resume_condition || '—'}
                                  </div>
                                ) : null}
                                {taskLink ? (
                                  <div style={{ fontSize: '12px', marginTop: '4px' }}>
                                    來源任務原文：
                                    <a href={taskLink} target="_blank" rel="noopener noreferrer">
                                      {taskLink}
                                    </a>
                                  </div>
                                ) : null}
                              </div>
                            );
                          })}
                        </div>
                      )}

                      {unparsedTasks.length > 0 ? (
                        <div style={S.alertWarn}>
                          <div style={{ fontWeight: 700, marginBottom: '4px' }}>
                            未辨識任務（僅供參考，不計入完成數）：
                          </div>
                          <pre style={S.pre}>{JSON.stringify(unparsedTasks, null, 2)}</pre>
                        </div>
                      ) : null}

                      {canMutate && wfStats.rawStatus !== 'completed' ? (
                        <>
                          <form onSubmit={handleAddTaskSubmit} style={{ ...S.subCard, ...S.col }}>
                            <strong style={{ fontSize: '13px' }}>
                              新增任務（{mode === 'local' ? 'add_step' : 'add_task'}）
                            </strong>
                            <div style={S.row}>
                              <label style={{ ...S.label, flex: '1 1 130px' }} htmlFor="wr-tk-id">
                                任務 ID *
                                <input
                                  id="wr-tk-id"
                                  required
                                  style={S.input}
                                  value={taskForm.id}
                                  onChange={(e) => setTaskForm({ ...taskForm, id: e.target.value })}
                                  placeholder="例如 T1"
                                />
                              </label>
                              <label style={{ ...S.label, flex: '2 1 220px' }} htmlFor="wr-tk-title">
                                任務標題 *
                                <input
                                  id="wr-tk-title"
                                  required
                                  style={S.input}
                                  value={taskForm.title}
                                  onChange={(e) => setTaskForm({ ...taskForm, title: e.target.value })}
                                />
                              </label>
                              <label style={{ ...S.label, flex: '1 1 160px' }} htmlFor="wr-tk-owner">
                                owner_skill *
                                <input
                                  id="wr-tk-owner"
                                  required
                                  style={S.input}
                                  value={taskForm.owner_skill}
                                  onChange={(e) => setTaskForm({ ...taskForm, owner_skill: e.target.value })}
                                />
                              </label>
                            </div>
                            {tasks.length > 0 ? (
                              <div style={{ fontSize: '12px' }}>
                                <strong>前置依賴（dependencies）：</strong>
                                <div style={S.row}>
                                  {tasks.map((t) => {
                                    const tid = String(t.id);
                                    const checked = taskForm.dependencies.includes(tid);
                                    return (
                                      <label key={tid} style={{ display: 'inline-flex', alignItems: 'center', gap: '4px' }}>
                                        <input
                                          type="checkbox"
                                          checked={checked}
                                          onChange={(e) => {
                                            setTaskForm((prev) => ({
                                              ...prev,
                                              dependencies: e.target.checked
                                                ? [...prev.dependencies, tid]
                                                : prev.dependencies.filter((d) => d !== tid),
                                            }));
                                          }}
                                        />
                                        {tid}
                                      </label>
                                    );
                                  })}
                                </div>
                              </div>
                            ) : null}
                            <div style={S.row}>
                              <button type="submit" style={S.btnPrimary} disabled={cmdSubmitting}>
                                提交新增任務
                              </button>
                            </div>
                          </form>

                          <form onSubmit={handleTransitionSubmit} style={{ ...S.subCard, ...S.col }}>
                            <strong style={{ fontSize: '13px' }}>
                              {mode === 'local'
                                ? '更新步驟狀態（update_step）'
                                : '狀態轉換與接續（transition，可在同一命令完成舊任務並啟動下一個任務）'}
                            </strong>
                            <div style={S.row}>
                              <label style={{ ...S.label, flex: '1 1 160px' }} htmlFor="wr-tr-task">
                                目標任務（task_id）
                                <select
                                  id="wr-tr-task"
                                  style={S.input}
                                  value={transitionForm.task_id}
                                  onChange={(e) => setTransitionForm({ ...transitionForm, task_id: e.target.value })}
                                >
                                  <option value="">（不選取任務）</option>
                                  {tasks.map((t) => (
                                    <option key={t.id} value={t.id}>
                                      {t.id} ({t.status}) - {t.title}
                                    </option>
                                  ))}
                                </select>
                              </label>
                              <label style={{ ...S.label, flex: '1 1 140px' }} htmlFor="wr-tr-status">
                                任務狀態（status）
                                <select
                                  id="wr-tr-status"
                                  style={S.input}
                                  value={transitionForm.status}
                                  onChange={(e) => setTransitionForm({ ...transitionForm, status: e.target.value })}
                                >
                                  <option value="">（不變更）</option>
                                  <option value="pending">pending</option>
                                  <option value="in_progress">in_progress</option>
                                  <option value="completed">completed</option>
                                  <option value="deferred">deferred</option>
                                </select>
                              </label>
                              {mode === 'human' ? (
                                <label style={{ ...S.label, flex: '1 1 150px' }} htmlFor="wr-tr-finding">
                                  任務 finding_status
                                  <select
                                    id="wr-tr-finding"
                                    style={S.input}
                                    value={transitionForm.finding_status}
                                    onChange={(e) =>
                                      setTransitionForm({ ...transitionForm, finding_status: e.target.value })
                                    }
                                  >
                                    <option value="">（未指定）</option>
                                    {FINDING_STATUSES.map((f) => (
                                      <option key={f} value={f}>
                                        {f}
                                      </option>
                                    ))}
                                  </select>
                                </label>
                              ) : null}
                            </div>

                            <label style={S.label} htmlFor="wr-tr-summary">
                              任務結果摘要（result_summary，completed 任務必填；evidence_ids 可為空）
                              <input
                                id="wr-tr-summary"
                                style={S.input}
                                value={transitionForm.result_summary}
                                onChange={(e) =>
                                  setTransitionForm({ ...transitionForm, result_summary: e.target.value })
                                }
                              />
                            </label>

                            {mode === 'human' ? (
                              <>
                                <div style={S.row}>
                                  <label style={{ ...S.label, flex: '1 1 200px' }} htmlFor="wr-tr-defer">
                                    延期理由（deferred_reason）
                                    <input
                                      id="wr-tr-defer"
                                      style={S.input}
                                      value={transitionForm.deferred_reason}
                                      onChange={(e) =>
                                        setTransitionForm({ ...transitionForm, deferred_reason: e.target.value })
                                      }
                                    />
                                  </label>
                                  <label style={{ ...S.label, flex: '1 1 200px' }} htmlFor="wr-tr-resume">
                                    恢復條件（resume_condition）
                                    <input
                                      id="wr-tr-resume"
                                      style={S.input}
                                      value={transitionForm.resume_condition}
                                      onChange={(e) =>
                                        setTransitionForm({ ...transitionForm, resume_condition: e.target.value })
                                      }
                                    />
                                  </label>
                                </div>

                                {evidences.length > 0 ? (
                                  <div style={{ fontSize: '12px' }}>
                                    <strong>關聯證據（evidence_ids，選填）：</strong>
                                    <div style={S.row}>
                                      {evidences.map((ev) => {
                                        const eid = String(ev.id);
                                        const checked = transitionForm.evidence_ids.includes(eid);
                                        return (
                                          <label key={eid} style={{ display: 'inline-flex', alignItems: 'center', gap: '4px' }}>
                                            <input
                                              type="checkbox"
                                              checked={checked}
                                              onChange={(e) => {
                                                setTransitionForm((prev) => ({
                                                  ...prev,
                                                  evidence_ids: e.target.checked
                                                    ? [...prev.evidence_ids, eid]
                                                    : prev.evidence_ids.filter((x) => x !== eid),
                                                }));
                                              }}
                                            />
                                            {eid}
                                          </label>
                                        );
                                      })}
                                    </div>
                                  </div>
                                ) : null}

                                <div style={S.row}>
                                  <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-tr-nexttask">
                                    接續啟動任務（next_task_id，限依賴已完成的 pending/deferred）
                                    <select
                                      id="wr-tr-nexttask"
                                      style={S.input}
                                      value={transitionForm.next_task_id}
                                      onChange={(e) =>
                                        setTransitionForm({ ...transitionForm, next_task_id: e.target.value })
                                      }
                                    >
                                      <option value="">（無）</option>
                                      {eligibleNextTasks.map((t) => (
                                        <option key={t.id} value={t.id}>
                                          {t.id} ({t.status}) - {t.title}
                                        </option>
                                      ))}
                                    </select>
                                  </label>

                                  <label style={{ ...S.label, flex: '1 1 150px' }} htmlFor="wr-tr-wfstatus">
                                    工作流狀態（workflow_status）
                                    <select
                                      id="wr-tr-wfstatus"
                                      style={S.input}
                                      value={transitionForm.workflow_status}
                                      onChange={(e) =>
                                        setTransitionForm({ ...transitionForm, workflow_status: e.target.value })
                                      }
                                    >
                                      <option value="">（不變更）</option>
                                      <option value="pending">pending</option>
                                      <option value="in_progress">in_progress</option>
                                      <option value="deferred">deferred</option>
                                      <option value="completed">completed</option>
                                    </select>
                                  </label>

                                  <label style={{ ...S.label, flex: '1 1 160px' }} htmlFor="wr-tr-wffinding">
                                    workflow_finding_status
                                    <select
                                      id="wr-tr-wffinding"
                                      style={S.input}
                                      value={transitionForm.workflow_finding_status}
                                      onChange={(e) =>
                                        setTransitionForm({
                                          ...transitionForm,
                                          workflow_finding_status: e.target.value,
                                        })
                                      }
                                    >
                                      <option value="">（未指定）</option>
                                      {FINDING_STATUSES.map((f) => (
                                        <option key={f} value={f}>
                                          {f}
                                        </option>
                                      ))}
                                    </select>
                                  </label>
                                </div>

                                <div style={S.row}>
                                  <label style={{ ...S.label, flex: '2 1 220px' }} htmlFor="wr-tr-wfres">
                                    工作流完成摘要（workflow_result）
                                    <input
                                      id="wr-tr-wfres"
                                      style={S.input}
                                      value={transitionForm.workflow_result}
                                      onChange={(e) =>
                                        setTransitionForm({ ...transitionForm, workflow_result: e.target.value })
                                      }
                                    />
                                  </label>
                                  <label style={{ ...S.label, flex: '1 1 160px' }} htmlFor="wr-tr-nstep">
                                    next_step
                                    <input
                                      id="wr-tr-nstep"
                                      style={S.input}
                                      value={transitionForm.next_step}
                                      onChange={(e) =>
                                        setTransitionForm({ ...transitionForm, next_step: e.target.value })
                                      }
                                    />
                                  </label>
                                  <label style={{ ...S.label, flex: '1 1 150px' }} htmlFor="wr-tr-nowner">
                                    next_owner
                                    <input
                                      id="wr-tr-nowner"
                                      style={S.input}
                                      value={transitionForm.next_owner}
                                      onChange={(e) =>
                                        setTransitionForm({ ...transitionForm, next_owner: e.target.value })
                                      }
                                    />
                                  </label>
                                </div>
                              </>
                            ) : null}

                            <div style={S.row}>
                              <button type="submit" style={S.btnPrimary} disabled={cmdSubmitting}>
                                提交狀態轉換
                              </button>
                            </div>
                          </form>
                        </>
                      ) : null}
                    </div>
                  ) : null}

                  {activeTab === 'documents' ? (
                    <div role="tabpanel" id="wr-panel-documents" aria-labelledby="wr-tab-documents" style={S.col}>
                      <div className="record-document-layout">
                        <div style={S.col}>
                          {[
                            { key: 'report', title: '文件報告' },
                            { key: 'structured', title: '結構化工作紀錄' },
                            { key: 'attachment', title: '其他附件' },
                          ].map((grp) => (
                            <div key={grp.key} style={S.subCard}>
                              <div style={{ fontWeight: 700, fontSize: '12px', marginBottom: '6px' }}>
                                {grp.title}（{docGroups[grp.key].length}）
                              </div>
                              {docGroups[grp.key].length === 0 ? (
                                <div style={S.muted}>無項目</div>
                              ) : (
                                <div style={S.col}>
                                  {docGroups[grp.key].map((doc) => {
                                    const active = doc.id === selectedDocId;
                                    const revToLoad = doc.latest_revision >= 1 ? doc.latest_revision : 1;
                                    return (
                                      <button
                                        key={doc.id}
                                        type="button"
                                        style={{ ...S.listItem, ...(active ? S.listItemActive : {}) }}
                                        onClick={() => loadDocumentRevision(doc, revToLoad)}
                                      >
                                        <div style={{ fontWeight: 600, fontSize: '13px', wordBreak: 'break-all' }}>
                                          {doc.name}
                                        </div>
                                        <div style={{ ...S.muted, wordBreak: 'break-all' }}>
                                          路徑：<code>{doc.path}</code>
                                        </div>
                                        <div style={S.row}>
                                          <span style={S.badge}>r{doc.latest_revision || 1}</span>
                                          {doc.required ? (
                                            <span style={{ ...S.badge, ...S.badgeInfo }}>必要</span>
                                          ) : null}
                                          {doc.latest_meta?.final ? (
                                            <span style={{ ...S.badge, ...S.badgeOk }}>final</span>
                                          ) : null}
                                          {doc.deleted ? (
                                            <span style={{ ...S.badge, ...S.badgeErr }}>已封存（歷史可讀）</span>
                                          ) : null}
                                        </div>
                                      </button>
                                    );
                                  })}
                                </div>
                              )}
                            </div>
                          ))}
                        </div>

                        <div style={S.col}>
                          {!selectedDoc ? (
                            <div style={S.alertInfo}>
                              文件原文採延遲載入：請先從左側清單選取文件與指定修訂版，才會請求原文並核對 SHA-256 雜湊。
                            </div>
                          ) : (
                            <div style={S.subCard}>
                              <div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: '8px', marginBottom: '8px' }}>
                                <div>
                                  <strong style={{ fontSize: '14px' }}>{selectedDoc.name}</strong>
                                  <div style={S.muted}>
                                    ID：<code>{selectedDoc.id}</code> ｜ 保存路徑：<code>{selectedDoc.path}</code> ｜ 類型：
                                    <code>{selectedDoc.kind}</code>
                                  </div>
                                  {selectedDoc.first_revision ? (
                                    <div style={S.muted}>
                                      首版資訊：r{selectedDoc.first_revision.revision}
                                      {selectedDoc.first_revision.created_at
                                        ? `（${selectedDoc.first_revision.created_at}）`
                                        : ''}
                                      {selectedDoc.deleted
                                        ? ` ｜ 封存墓碑：${selectedDoc.deleted_at || '已封存，歷史修訂仍可查閱'}`
                                        : ''}
                                    </div>
                                  ) : null}
                                </div>

                                <div style={S.row}>
                                  <label style={{ ...S.label, flexDirection: 'row', alignItems: 'center' }} htmlFor="wr-doc-rev">
                                    精確修訂版：
                                    <select
                                      id="wr-doc-rev"
                                      style={S.input}
                                      value={selectedDocRev}
                                      onChange={(e) => loadDocumentRevision(selectedDoc, Number(e.target.value))}
                                    >
                                      {selectedDoc.revisions.map((r) => (
                                        <option key={r.revision} value={r.revision}>
                                          r{r.revision}
                                          {r.final ? ' [final]' : ''}
                                          {r.relation ? ` (${r.relation})` : ''}
                                        </option>
                                      ))}
                                    </select>
                                  </label>

                                  <button
                                    type="button"
                                    style={docViewMode === 'preview' ? S.btnPrimary : S.btn}
                                    onClick={() => setDocViewMode('preview')}
                                  >
                                    閱讀檢視
                                  </button>
                                  <button
                                    type="button"
                                    style={docViewMode === 'raw' ? S.btnPrimary : S.btn}
                                    onClick={() => setDocViewMode('raw')}
                                  >
                                    原文（Raw）
                                  </button>
                                  <button
                                    type="button"
                                    style={S.btn}
                                    disabled={!docContentState.data}
                                    onClick={() => {
                                      const baseName = selectedDoc.path.split('/').pop() || selectedDoc.id;
                                      triggerFileDownload(
                                        `r${selectedDocRev}-${baseName}`,
                                        docContentState.data?.content || '',
                                        'text/plain;charset=utf-8'
                                      );
                                    }}
                                  >
                                    下載此版本
                                  </button>
                                </div>
                              </div>

                              <div style={{ marginBottom: '8px' }}>
                                {docContentState.revMismatch || docContentState.hashStatus === 'mismatch' ? (
                                  <div role="alert" style={S.alertErr}>
                                    版本或雜湊不符，不可當作已核對內容！
                                    預期修訂 r{selectedDocRev} / 回傳 r{docContentState.data?.revision ?? '—'}；
                                    預期雜湊 <code>{docContentState.expectedHash || '—'}</code> / 實際計算{' '}
                                    <code>{docContentState.computedHash || '—'}</code>
                                  </div>
                                ) : docContentState.hashStatus === 'verified' ? (
                                  <div style={S.alertOk}>
                                    已核對精確修訂 r{selectedDocRev} 與 SHA-256 雜湊相符：
                                    <code>{docContentState.computedHash}</code>
                                  </div>
                                ) : docContentState.hashStatus === 'checking' ? (
                                  <div role="status" style={S.alertInfo}>
                                    正在載入精確版本並核對 SHA-256 雜湊…
                                  </div>
                                ) : docContentState.data ? (
                                  <div style={S.alertWarn}>
                                    雜湊核對狀態：
                                    {docContentState.hashStatus === 'unsupported'
                                      ? '目前瀏覽器環境不支援 SubtleCrypto，請改查原文雜湊欄位。'
                                      : '伺服器未提供預期雜湊供比對。'}
                                    {docContentState.computedHash ? (
                                      <span>
                                        {' '}本機計算：<code>{docContentState.computedHash}</code>
                                      </span>
                                    ) : null}
                                  </div>
                                ) : null}
                              </div>

                              {docContentState.error ? (
                                <div style={S.col}>
                                  <div role="alert" style={S.alertErr}>
                                    載入文件原文失敗：{docContentState.error}
                                  </div>
                                  {selectedDoc.summary ? (
                                    <div style={S.alertWarn}>
                                      <strong>回退摘要（可能不完整，非已核對原文）：</strong>
                                      <div>{String(selectedDoc.summary)}</div>
                                    </div>
                                  ) : null}
                                </div>
                              ) : null}

                              {docContentState.data ? (
                                (() => {
                                  const fullText = docContentState.data.content || '';
                                  if (fullText.length === 0) {
                                    return <div style={S.alertInfo}>沒有內容（此修訂為空字串）。</div>;
                                  }
                                  const isLarge = fullText.length > LARGE_PREVIEW_CHAR_LIMIT;
                                  const displayText =
                                    isLarge && !docExpandAllLarge
                                      ? fullText.slice(0, LARGE_PREVIEW_CHAR_LIMIT)
                                      : fullText;

                                  return (
                                    <div style={S.col}>
                                      {isLarge ? (
                                        <div style={S.alertWarn}>
                                          文件超過 {LARGE_PREVIEW_CHAR_LIMIT.toLocaleString()} 字元（共{' '}
                                          {fullText.length.toLocaleString()} 字元）。閱讀模式預設截短顯示，不改寫已保存內容。
                                          <div style={{ ...S.row, marginTop: '6px' }}>
                                            <button
                                              type="button"
                                              style={S.btn}
                                              onClick={() => setDocExpandAllLarge((v) => !v)}
                                            >
                                              {docExpandAllLarge ? '恢復截短閱讀' : '顯示完整原文'}
                                            </button>
                                            <button
                                              type="button"
                                              style={S.btn}
                                              onClick={() => {
                                                const baseName = selectedDoc.path.split('/').pop() || selectedDoc.id;
                                                triggerFileDownload(
                                                  `r${selectedDocRev}-${baseName}`,
                                                  fullText,
                                                  'text/plain;charset=utf-8'
                                                );
                                              }}
                                            >
                                              下載完整版本
                                            </button>
                                          </div>
                                        </div>
                                      ) : null}

                                      {docViewMode === 'raw' ? (
                                        <pre style={S.pre}>{displayText}</pre>
                                      ) : parsedStructuredDoc ? (
                                        <div style={S.col}>
                                          {!parsedStructuredDoc.ok || parsedStructuredDoc.warnings.length > 0 ? (
                                            <div role="alert" style={S.alertWarn}>
                                              <div style={{ fontWeight: 700 }}>
                                                {parsedStructuredDoc.format.toUpperCase()} 解析警示（下方附完整原文供核對）：
                                              </div>
                                              {parsedStructuredDoc.error ? (
                                                <div>錯誤：{parsedStructuredDoc.error}</div>
                                              ) : null}
                                              {parsedStructuredDoc.warnings.map((w, idx) => (
                                                <div key={idx}>• {w}</div>
                                              ))}
                                            </div>
                                          ) : null}

                                          {parsedStructuredDoc.ok ? (
                                            <div style={S.card}>
                                              <div style={{ ...S.row, marginBottom: '6px' }}>
                                                <button
                                                  type="button"
                                                  style={S.btn}
                                                  onClick={() => {
                                                    setDocStructDepth((d) => d + 3);
                                                    setDocStructNodes((n) => n + 200);
                                                  }}
                                                >
                                                  放寬展開上限
                                                </button>
                                              </div>
                                              <StructuredValueTree
                                                value={parsedStructuredDoc.value}
                                                maxDepth={docStructDepth}
                                                maxNodes={docStructNodes}
                                              />
                                            </div>
                                          ) : null}

                                          {!parsedStructuredDoc.ok || parsedStructuredDoc.warnings.length > 0 ? (
                                            <pre style={S.pre}>{displayText}</pre>
                                          ) : null}
                                        </div>
                                      ) : String(selectedDoc.kind).toLowerCase().includes('markdown') ||
                                        selectedDoc.path.toLowerCase().endsWith('.md') ? (
                                        <div style={S.card}>
                                          <SafeMarkdownView
                                            content={displayText}
                                            linkCtx={{
                                              currentDocPath: selectedDoc.path,
                                              documents,
                                              trustedRepo,
                                              onOpenDocument: openDocumentFromLink,
                                            }}
                                          />
                                        </div>
                                      ) : (
                                        <pre style={S.pre}>{displayText}</pre>
                                      )}
                                    </div>
                                  );
                                })()
                              ) : null}
                            </div>
                          )}

                          {canMutate ? (
                            <form onSubmit={handleDocCommandSubmit} style={{ ...S.subCard, ...S.col }}>
                              <strong style={{ fontSize: '13px' }}>
                                文件操作（document：create / revise / rename / archive）
                              </strong>
                              <div style={S.row}>
                                <label style={S.label} htmlFor="wr-df-action">
                                  動作（action）
                                  <select
                                    id="wr-df-action"
                                    style={S.input}
                                    value={docForm.action}
                                    onChange={(e) => setDocForm({ ...docForm, action: e.target.value })}
                                  >
                                    {DOC_ACTIONS.map((a) => (
                                      <option key={a} value={a}>
                                        {a}
                                      </option>
                                    ))}
                                  </select>
                                </label>
                                <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-df-id">
                                  文件 ID *
                                  <div style={S.row}>
                                    <input
                                      id="wr-df-id"
                                      required
                                      style={{ ...S.input, flex: 1 }}
                                      value={docForm.id}
                                      onChange={(e) => setDocForm({ ...docForm, id: e.target.value })}
                                      placeholder="例如 spec-notes.md"
                                    />
                                    {selectedDoc ? (
                                      <button
                                        type="button"
                                        style={S.btn}
                                        onClick={() =>
                                          setDocForm((prev) => ({
                                            ...prev,
                                            id: selectedDoc.id,
                                            name: selectedDoc.name,
                                          }))
                                        }
                                      >
                                        帶入所選
                                      </button>
                                    ) : null}
                                  </div>
                                </label>

                                {docForm.action === 'create' || docForm.action === 'rename' ? (
                                  <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-df-name">
                                    顯示名稱（name）{docForm.action === 'rename' ? ' *' : ''}
                                    <input
                                      id="wr-df-name"
                                      required={docForm.action === 'rename'}
                                      style={S.input}
                                      value={docForm.name}
                                      onChange={(e) => setDocForm({ ...docForm, name: e.target.value })}
                                    />
                                  </label>
                                ) : null}
                              </div>

                              {docForm.action === 'create' || docForm.action === 'revise' ? (
                                <>
                                  <label style={S.label} htmlFor="wr-df-content">
                                    內容（UTF-8：{utf8ByteLength(docForm.content).toLocaleString()} /{' '}
                                    {MAX_DOC_CONTENT_BYTES.toLocaleString()} bytes，允許空字串）
                                    <textarea
                                      id="wr-df-content"
                                      rows={5}
                                      style={S.textarea}
                                      value={docForm.content}
                                      onChange={(e) => setDocForm({ ...docForm, content: e.target.value })}
                                    />
                                  </label>
                                  <div style={S.row}>
                                    {docForm.action === 'create' ? (
                                      <label style={{ display: 'inline-flex', alignItems: 'center', gap: '6px', fontSize: '13px' }}>
                                        <input
                                          type="checkbox"
                                          checked={docForm.required}
                                          onChange={(e) => setDocForm({ ...docForm, required: e.target.checked })}
                                        />
                                        必要文件（required）
                                      </label>
                                    ) : null}
                                    <label style={{ display: 'inline-flex', alignItems: 'center', gap: '6px', fontSize: '13px' }}>
                                      <input
                                        type="checkbox"
                                        checked={docForm.final}
                                        onChange={(e) => setDocForm({ ...docForm, final: e.target.checked })}
                                      />
                                      標記定稿（final）
                                    </label>
                                    <label style={{ ...S.label, flexDirection: 'row', alignItems: 'center' }} htmlFor="wr-df-rel">
                                      修訂關係（relation{docSelectedForForm?.latest_meta?.final ? '，前版為 final 時必填' : ''}）：
                                      <select
                                        id="wr-df-rel"
                                        style={S.input}
                                        value={docForm.relation}
                                        onChange={(e) => setDocForm({ ...docForm, relation: e.target.value })}
                                      >
                                        <option value="">（無）</option>
                                        {DOC_RELATIONS.map((rel) => (
                                          <option key={rel} value={rel}>
                                            {rel}
                                          </option>
                                        ))}
                                      </select>
                                    </label>
                                  </div>
                                </>
                              ) : null}

                              {docForm.action === 'archive' && docSelectedForForm?.required ? (
                                <div role="alert" style={S.alertErr}>
                                  僅 optional 文件可封存；此文件為必要文件（required_document_archive_forbidden）。
                                </div>
                              ) : null}

                              {docSelectedForForm?.deleted ? (
                                <div role="alert" style={S.alertWarn}>
                                  此文件已封存（deleted），不可再執行 revise / rename / archive；歷史修訂仍可唯讀查閱。
                                </div>
                              ) : null}

                              <div style={S.row}>
                                <button
                                  type="submit"
                                  style={S.btnPrimary}
                                  disabled={
                                    cmdSubmitting ||
                                    (docForm.action === 'archive' && Boolean(docSelectedForForm?.required)) ||
                                    (docForm.action !== 'create' && Boolean(docSelectedForForm?.deleted))
                                  }
                                >
                                  提交文件命令
                                </button>
                              </div>
                            </form>
                          ) : null}
                        </div>
                      </div>
                    </div>
                  ) : null}

                  {activeTab === 'logs' ? (
                    <div role="tabpanel" id="wr-panel-logs" aria-labelledby="wr-tab-logs" style={S.col}>
                      {canMutate ? (
                        <form onSubmit={handleLogSubmit} style={{ ...S.subCard, ...S.col }}>
                          <label style={S.label} htmlFor="wr-log-text">
                            新增工作日誌（log，UTF-8：{utf8ByteLength(logFormText).toLocaleString()} /{' '}
                            {MAX_LOG_BYTES.toLocaleString()} bytes）
                            <textarea
                              id="wr-log-text"
                              rows={3}
                              style={S.textarea}
                              value={logFormText}
                              onChange={(e) => setLogFormText(e.target.value)}
                              placeholder="輸入紀錄內容…"
                            />
                          </label>
                          <div>
                            <button type="submit" style={S.btnPrimary} disabled={cmdSubmitting || !logFormText.trim()}>
                              提交日誌
                            </button>
                          </div>
                        </form>
                      ) : null}

                      <div style={S.subCard}>
                        <strong style={{ fontSize: '13px' }}>日誌項目（{logs.length}）</strong>
                        {logs.length === 0 ? (
                          <div style={{ ...S.muted, marginTop: '6px' }}>尚無日誌紀錄。</div>
                        ) : (
                          <div style={{ ...S.col, marginTop: '6px' }}>
                            {logs.map((item, idx) => (
                              <div key={item.id || item.operation_id || idx} style={S.card}>
                                <div style={S.muted}>
                                  時間：{item.at || item.created_at || '—'} ｜ ID：
                                  <code>{item.id || item.operation_id || idx + 1}</code>
                                </div>
                                <div style={{ whiteSpace: 'pre-wrap', fontSize: '13px', marginTop: '4px' }}>
                                  {item.text || ''}
                                </div>
                              </div>
                            ))}
                          </div>
                        )}
                      </div>

                      <div style={S.subCard}>
                        <strong style={{ fontSize: '13px' }}>事件歷史（events：{events.length}）</strong>
                        {events.length === 0 ? (
                          <div style={{ ...S.muted, marginTop: '6px' }}>尚無事件紀錄。</div>
                        ) : (
                          <pre style={{ ...S.pre, marginTop: '6px', maxHeight: '280px', overflowY: 'auto' }}>
                            {JSON.stringify(events, null, 2)}
                          </pre>
                        )}
                      </div>
                    </div>
                  ) : null}

                  {activeTab === 'handoff' ? (
                    <div role="tabpanel" id="wr-panel-handoff" aria-labelledby="wr-tab-handoff" style={S.col}>
                      <div style={S.subCard}>
                        <div><strong>目前下一步（next_step）：</strong>{workflow.next_step || '—'}</div>
                        <div><strong>目前負責人（next_owner）：</strong>{workflow.next_owner || '—'}</div>
                      </div>

                      {handoffs.length === 0 ? (
                        <div style={S.alertInfo}>尚無歷史交接紀錄。</div>
                      ) : (
                        <div style={S.col}>
                          {handoffs.map((h, idx) => (
                            <div key={h.id || idx} style={S.subCard}>
                              <div style={S.muted}>時間：{h.at || h.created_at || '—'}</div>
                              <div><strong>下一步：</strong>{h.next_step || '—'} ｜ <strong>負責人：</strong>{h.next_owner || '—'}</div>
                              <div style={{ fontSize: '12px' }}>
                                <strong>Blockers：</strong>{(h.blockers || []).join('；') || '無'}
                              </div>
                              <div style={{ fontSize: '12px' }}>
                                <strong>Failures：</strong>{(h.failures || []).join('；') || '無'}
                              </div>
                              <div style={{ fontSize: '12px' }}>
                                <strong>Limitations：</strong>{(h.limitations || []).join('；') || '無'}
                              </div>
                            </div>
                          ))}
                        </div>
                      )}

                      {canMutate ? (
                        <form onSubmit={handleHandoffSubmit} style={{ ...S.subCard, ...S.col }}>
                          <strong style={{ fontSize: '13px' }}>提交交接（handoff）</strong>
                          <div style={S.row}>
                            <label style={{ ...S.label, flex: '1 1 200px' }} htmlFor="wr-ho-next">
                              next_step *
                              <input
                                id="wr-ho-next"
                                required
                                style={S.input}
                                value={handoffForm.next_step}
                                onChange={(e) => setHandoffForm({ ...handoffForm, next_step: e.target.value })}
                              />
                            </label>
                            <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-ho-owner">
                              next_owner *
                              <input
                                id="wr-ho-owner"
                                required
                                style={S.input}
                                value={handoffForm.next_owner}
                                onChange={(e) => setHandoffForm({ ...handoffForm, next_owner: e.target.value })}
                              />
                            </label>
                          </div>
                          <div style={S.row}>
                            <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-ho-blockers">
                              blockers（每行一項，可空）
                              <textarea
                                id="wr-ho-blockers"
                                rows={2}
                                style={S.textarea}
                                value={handoffForm.blockersText}
                                onChange={(e) => setHandoffForm({ ...handoffForm, blockersText: e.target.value })}
                              />
                            </label>
                            <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-ho-failures">
                              failures（每行一項，可空）
                              <textarea
                                id="wr-ho-failures"
                                rows={2}
                                style={S.textarea}
                                value={handoffForm.failuresText}
                                onChange={(e) => setHandoffForm({ ...handoffForm, failuresText: e.target.value })}
                              />
                            </label>
                            <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-ho-limits">
                              limitations（每行一項，可空）
                              <textarea
                                id="wr-ho-limits"
                                rows={2}
                                style={S.textarea}
                                value={handoffForm.limitationsText}
                                onChange={(e) => setHandoffForm({ ...handoffForm, limitationsText: e.target.value })}
                              />
                            </label>
                          </div>
                          <div>
                            <button type="submit" style={S.btnPrimary} disabled={cmdSubmitting}>
                              提交交接
                            </button>
                          </div>
                        </form>
                      ) : null}
                    </div>
                  ) : null}

                  {activeTab === 'evidence' ? (
                    <div role="tabpanel" id="wr-panel-evidence" aria-labelledby="wr-tab-evidence" style={S.col}>
                      {evidences.length === 0 ? (
                        <div style={S.alertInfo}>尚無證據紀錄。</div>
                      ) : (
                        <div style={S.col}>
                          {evidences.map((ev, idx) => (
                            <div key={ev.id || idx} style={S.subCard}>
                              <div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: '6px' }}>
                                <strong><code>{ev.id || `ev-${idx + 1}`}</code></strong>
                                <span
                                  style={{
                                    ...S.badge,
                                    ...(ev.outcome === 'passed'
                                      ? S.badgeOk
                                      : ev.outcome === 'failed'
                                        ? S.badgeErr
                                        : S.badgeWarn),
                                  }}
                                >
                                  {ev.outcome || 'unknown'}
                                </span>
                              </div>
                              <div style={{ fontSize: '12px', marginTop: '4px' }}>
                                <strong>命令：</strong><code>{ev.command || '—'}</code>
                              </div>
                              <div style={{ fontSize: '12px' }}>
                                <strong>結果：</strong>{ev.result || '—'}
                              </div>
                              <div style={S.muted}>
                                觀測時間：{ev.observed_at || ev.at || '—'} ｜ source_commit：
                                <code>{ev.source_commit || '未填寫'}</code>
                              </div>
                              {ev.environment && Object.keys(ev.environment).length > 0 ? (
                                <pre style={{ ...S.pre, marginTop: '4px' }}>
                                  {JSON.stringify(ev.environment, null, 2)}
                                </pre>
                              ) : null}
                            </div>
                          ))}
                        </div>
                      )}

                      {canMutate ? (
                        <form onSubmit={handleEvidenceSubmit} style={{ ...S.subCard, ...S.col }}>
                          <strong style={{ fontSize: '13px' }}>
                            新增驗證證據
                          </strong>
                          <div style={S.row}>
                            <label style={{ ...S.label, flex: '1 1 130px' }} htmlFor="wr-ev-id">
                              證據 ID *
                              <input
                                id="wr-ev-id"
                                required
                                style={S.input}
                                value={evidenceForm.id}
                                onChange={(e) => setEvidenceForm({ ...evidenceForm, id: e.target.value })}
                                placeholder="例如 ev-test-1"
                              />
                            </label>
                            <label style={{ ...S.label, flex: '1 1 150px' }} htmlFor="wr-ev-outcome">
                              結果判定（outcome）*
                              <select
                                id="wr-ev-outcome"
                                style={S.input}
                                value={evidenceForm.outcome}
                                onChange={(e) => setEvidenceForm({ ...evidenceForm, outcome: e.target.value })}
                              >
                                {EVIDENCE_OUTCOMES.map((o) => (
                                  <option key={o} value={o}>
                                    {o}
                                  </option>
                                ))}
                              </select>
                            </label>
                            <label style={{ ...S.label, flex: '1 1 180px' }} htmlFor="wr-ev-commit">
                              source_commit（選填）
                              <input
                                id="wr-ev-commit"
                                style={S.input}
                                value={evidenceForm.source_commit}
                                onChange={(e) => setEvidenceForm({ ...evidenceForm, source_commit: e.target.value })}
                              />
                            </label>
                          </div>
                          <label style={S.label} htmlFor="wr-ev-cmd">
                            執行命令（command）*
                            <input
                              id="wr-ev-cmd"
                              required
                              style={S.input}
                              value={evidenceForm.command}
                              onChange={(e) => setEvidenceForm({ ...evidenceForm, command: e.target.value })}
                            />
                          </label>
                          <label style={S.label} htmlFor="wr-ev-result">
                            執行結果（result）*
                            <textarea
                              id="wr-ev-result"
                              required
                              rows={2}
                              style={S.textarea}
                              value={evidenceForm.result}
                              onChange={(e) => setEvidenceForm({ ...evidenceForm, result: e.target.value })}
                            />
                          </label>
                          <label style={S.label} htmlFor="wr-ev-env">
                            環境中繼資料（environment JSON 物件，可為 {'{}'}）
                            <textarea
                              id="wr-ev-env"
                              rows={2}
                              style={S.textarea}
                              value={evidenceForm.environmentText}
                              onChange={(e) => setEvidenceForm({ ...evidenceForm, environmentText: e.target.value })}
                            />
                          </label>
                          <div>
                            <button type="submit" style={S.btnPrimary} disabled={cmdSubmitting}>
                              提交證據
                            </button>
                          </div>
                        </form>
                      ) : null}
                    </div>
                  ) : null}
                </>
              ) : null}
            </div>
          )}
        </main>
      </div>
    </section>
  );
}
