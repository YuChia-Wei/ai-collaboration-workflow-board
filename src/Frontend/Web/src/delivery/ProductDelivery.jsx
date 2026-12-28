import React, { useEffect, useRef, useState } from "react";
import { DeliveryEditor } from "./DeliveryEditor.jsx";
import { statusCardType } from "../backlog/StatusBoard.jsx";
import { Dialog, Icon } from "../ui.jsx";
import { withItemLabels } from "../backlog/itemLabels.js";
import { DeliverySettings, Environments, Handoffs, ItemSummary } from "./DeliveryViews.jsx";
import { closureReminders } from "./closureReminders.js";
import "./delivery.css";

const query = () => new URLSearchParams(window.location.search);

function deliveryHref(itemId, action) {
  const url = new URL(location.href);
  url.searchParams.set("board", "delivery");
  if (itemId) url.searchParams.set("deliveryItem", itemId);
  else url.searchParams.delete("deliveryItem");
  if (action) url.searchParams.delete("deliveryView");
  if (action) url.searchParams.set("deliveryAction", action);
  else url.searchParams.delete("deliveryAction");
  return url.href;
}

export function DeliveryLink({ itemId, children, action }) {
  return <a href={deliveryHref(itemId, action)}>{children || "查看交付與環境"}</a>;
}

function setFilter(name, value) {
  const url = new URL(location.href);
  if (value) url.searchParams.set(name, value);
  else url.searchParams.delete(name);
  history.replaceState(null, "", url);
}

async function read(url, signal) {
  const response = await fetch(url, { signal });
  if (!response.ok) throw new Error("資料讀取失敗（" + response.status + "）。");
  return response.json();
}

function useResource(url, refresh = 0) {
  const [result, setResult] = useState({ data: null, error: "", url: "" });
  useEffect(() => {
    const controller = new AbortController();
    if (url) read(url, controller.signal)
      .then(data => { if (!controller.signal.aborted) setResult({ data, error: "", url, refresh }); })
      .catch(e => { if (!controller.signal.aborted) setResult({ data: null, error: e.message, url, refresh }); });
    return () => controller.abort();
  }, [url, refresh]);
  return url && result.url === url && result.refresh === refresh ? result : { data: null, error: "" };
}

function useFilters() {
  const [recipient, setRecipient] = useState(() => query().get("recipient") || "");
  const [environment, setEnvironment] = useState(() => query().get("environment") || "");
  return { recipient, environment,
    onRecipient: v => { setFilter("recipient", v); setRecipient(v); },
    onEnvironment: v => { setFilter("environment", v); setEnvironment(v); },
    search: new URLSearchParams({ ...(recipient && { recipient }), ...(environment && { environment }) }).toString() };
}

// A product may have two customer environments with the same name, even the same purpose.
// Keep the stored name for editing and the environment ID for all commands.
function labelEnvironments(list) {
  const groups = Map.groupBy(list, env => env.name);
  return list.map(env => {
    const group = groups.get(env.name);
    const suffix = group.length === 1 ? "" :
      "（" + (group.indexOf(env) + 1) + "）" + (env.purpose ? " · " + env.purpose : "");
    return { ...env, displayName: env.name + suffix };
  });
}

function Filters({ model, filters }) {
  const recipients = [...new Set([filters.recipient, model.policy.recipient, ...model.handoffs.map(h => h.recipient)].filter(Boolean))];
  const environments = labelEnvironments(model.environments);
  const primary = environments.find(e => e.environment_id === model.policy.primary_environment_id);
  return <div className="delivery-filters">
    <label>交付對象<select aria-label="交付對象" value={filters.recipient} onChange={e => filters.onRecipient(e.target.value)}>
      <option value="">全部對象</option>{recipients.map(r => <option key={r}>{r}</option>)}</select></label>
    <label>環境<select aria-label="環境" value={filters.environment} onChange={e => filters.onEnvironment(e.target.value)}>
      <option value="">{primary ? "主要環境 · " + primary.displayName : "選擇環境"}</option>
      {filters.environment && !model.environments.some(e => e.environment_id === filters.environment) &&
        <option value={filters.environment}>找不到指定環境</option>}
      {environments.map(e => <option key={e.environment_id} value={e.environment_id}>
        {e.displayName}{e.retired ? "（已停用）" : ""}</option>)}</select></label>
  </div>;
}

export function DeliveryMilestones({ productId, board, kind, canPlan }) {
  const filters = useFilters();
  const [dropTarget, setDropTarget] = useState(null);
  const base = "/api/local/products/" + productId + "/delivery";
  const [retry, setRetry] = useState(0);
  const model = useResource(base, retry);
  const lanes = useResource(base + "/milestones?" + filters.search, retry);
  const cards = board.items.filter(i => i.kind === kind);
  if (!cards.length) return null;
  if (model.error || lanes.error) return <p role="alert">{model.error || lanes.error} <button onClick={() => setRetry(r => r + 1)}>重讀交付狀態</button></p>;
  if (!model.data || !lanes.data) return <p>讀取交付狀態…</p>;
  const active = filters.environment || model.data.policy.primary_environment_id;
  const reminders = closureReminders(model.data, cards,
    model.data.handoffs.filter(h => !filters.recipient || h.recipient === filters.recipient),
    model.data.attempts.filter(a => a.environment_id === active));
  const milestones = [
    { key: "delivered", label: "已交付", action: "draft", hint: "建立交付草案" },
    { key: "deployed", label: "已部署", action: "attempt", hint: "記錄部署" },
  ];
  return <section className="delivery-milestones" aria-label="交付與部署狀態">
    <h2>交付與部署狀態</h2>
    {canPlan &&
      <p>將上方卡片拖到此處可開啟登錄表單。確認交付或核對環境版本後，符合條件的卡片才會出現在下方。</p>}
    <Filters model={model.data} filters={filters} />
    {lanes.data.awaiting_observation && <p>有部署紀錄尚待核對實際版本。最近確認的版本為 {lanes.data.last_observation?.artifact || "未知"}。</p>}
    <div className="lanes">
      {milestones.map(({ key, label, action, hint }) => {
        const matches = cards.filter(item => lanes.data[key].includes(item.id));
        return <section key={key} aria-label={label} data-target={dropTarget === key || undefined}
          onDragOver={e => {
            if (!canPlan || !e.dataTransfer.types.includes(statusCardType)) return;
            e.preventDefault();
            e.dataTransfer.dropEffect = "move";
            setDropTarget(key);
          }}
          onDragLeave={e => { if (!e.currentTarget.contains(e.relatedTarget)) setDropTarget(null); }}
          onDrop={e => {
            e.preventDefault();
            setDropTarget(null);
            const id = e.dataTransfer.getData(statusCardType);
            if (canPlan && cards.some(i => i.id === id)) location.assign(deliveryHref(id, action));
          }}>
          <h3>{label}</h3>
          {dropTarget === key && <p>放開以{hint}</p>}
          {matches.length === 0 && !dropTarget && <p>尚無符合條件的項目</p>}
          {matches.map(item => <DeliveryLink key={item.id} itemId={item.id}>
            <span className="kind" data-kind={kind} aria-hidden="true">{kind === "User Story" ? "US" : kind[0]}</span>
            {item.title}{key === "deployed" && reminders.has(item.id) &&
              <span className="delivery-pill warn" title="已整項交付並核對部署版本，請確認是否可以關單">尚未關閉</span>}
            <Icon name="go" size={15}/>
          </DeliveryLink>)}
        </section>;
      })}
    </div>
  </section>;
}

function CardPicker({ items, selected }) {
  const [search, setSearch] = useState("");
  const results = items.filter(i => [i.id, i.title, i.kind].some(s => s.toLowerCase().includes(search.trim().toLowerCase())));
  return <div className="delivery-picker">
    <input type="search" value={search} aria-label="搜尋需求" placeholder="搜尋標題、類型或識別"
      onChange={e => setSearch(e.target.value)}/>
    <div className="delivery-list">
      <a href={deliveryHref("")} aria-current={!selected ? "page" : undefined}><Icon name="layers"/>整個產品</a>
      {results.map(i => <a key={i.id} href={deliveryHref(i.id)} aria-current={i.id === selected ? "page" : undefined}>
        <span className="delivery-kind" title={i.kind}>{i.kind === "User Story" ? "US" : i.kind[0]}</span>
        <span>{i.title}<small>{i.kind}{i.createdLabel && " · " + i.createdLabel}</small></span><Icon name="right" size={16}/>
      </a>)}
      {!results.length && <p>沒有符合的需求。</p>}
    </div>
  </div>;
}

const views = { handoffs: "交付清單", environments: "環境部署", settings: "設定" };
const titles = {
  draft: "新增交付", record: "確認交付", attempt: "記錄部署", retry: "記錄重試", rollback: "記錄回復",
  observe: "核對版本", policy: "編輯交付設定", applicability: "編輯部署設定", environment: "新增環境"
};
const messages = {
  draft: "已儲存草案。收到交付證據後，再從清單確認交付。",
  record: "已保存交付紀錄與證據。", attempt: "已保存部署紀錄。請核對環境中的實際版本。",
  observe: "已保存版本查核紀錄。", environment: "已儲存環境。", policy: "已儲存交付設定。", applicability: "已儲存需求部署設定。"
};
const errors = {
  revision_conflict: "交付紀錄已由其他人更新，請重新讀取後再操作。",
  delivery_policy_mismatch: "請核對交付設定中指定的對象和必要證據類別。",
  handoff_artifact_mismatch: "此交付與部署必須使用相同的確切版本。",
  handoff_already_recorded: "這份草案已確認交付，請重新讀取。",
  handoff_not_found: "找不到指定的交付，請重新讀取。",
  invalid_handoff_scope: "部署範圍超出這次交付的成果，請核對範圍。",
  invalid_delivery_scope: "請選擇不重複的需求，至少包含一項成果。",
  delivery_item_not_found: "找不到指定的需求，請重新讀取。",
  primary_environment_in_use: "請先在交付設定更換主要環境，再停用這個環境。",
  environment_retired: "此環境已停用，請選擇其他環境。",
  environment_not_found: "找不到目標環境，請重新選擇。",
  conflicting_environment_observation: "同一時間已有不同的版本紀錄，請核對查核時間。",
  deployment_not_applicable: "範圍包含不需要部署的需求，請調整成果範圍。",
  invalid_retry: "只能在原環境重試同版本的失敗部署。",
  invalid_rollback: "請填寫其他確切版本作為回復目標。",
  invalid_previous_attempt: "請核對原部署紀錄與發生時間。",
  exact_artifact_required: "請提供確切版本，不能使用浮動標記。",
  invalid_occurrence_time: "請確認實際發生時間。",
  invalid_delivery_text: "請確認必填欄位都有內容，不能只有空白。",
  plan_required: "目前沒有編輯權限。"
};

function initialEditor() {
  const type = query().get("deliveryAction");
  return ["draft", "attempt"].includes(type) ? { type, context: {} } : null;
}

export function ProductDelivery({ product, canPlan }) {
  const url = "/api/local/products/" + product.id;
  const key = "workflow-board/delivery/" + product.id;
  const [version, setVersion] = useState(0);
  const model = useResource(url + "/delivery", version);
  const backlog = useResource(url + "/backlog", version);
  const filters = useFilters();
  const itemId = query().get("deliveryItem") || "";
  const [view, setView] = useState(() => {
    const requested = query().get("deliveryView");
    if (query().get("deliveryAction") === "attempt") return "environments";
    return Object.hasOwn(views, requested) ? requested : "handoffs";
  });
  const activeId = filters.environment || model.data?.policy.primary_environment_id ||
    model.data?.environments.find(e => !e.retired)?.environment_id || model.data?.environments[0]?.environment_id;
  const labelled = model.data && { ...model.data, environments: labelEnvironments(model.data.environments) };
  const environment = labelled?.environments.find(e => e.environment_id === activeId);
  const [targetAttempt, setTargetAttempt] = useState("");
  const params = new URLSearchParams(filters.search);
  if (activeId) params.set("environment", activeId);
  const item = useResource(itemId && model.data ? url + "/delivery/items/" + encodeURIComponent(itemId) + "?" + params : null, version);
  const [notice, setNotice] = useState("");
  const [picking, setPicking] = useState(false);
  const [pending, setPending] = useState(() => {
    try { return JSON.parse(sessionStorage.getItem(key)); } catch { return null; }
  });
  const [editing, setEditing] = useState(() => canPlan && !pending ? initialEditor() : null);
  useEffect(() => {
    // Returning after editing an item can restore the entire old page from the browser cache.
    const onReturn = event => { if (event.persisted && !editing) setVersion(n => n + 1); };
    window.addEventListener("pageshow", onReturn);
    return () => window.removeEventListener("pageshow", onReturn);
  }, [editing]);
  const lock = useRef(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  function switchView(name) {
    setFilter("deliveryView", name === "handoffs" ? "" : name);
    setTargetAttempt("");
    setView(name);
    setNotice("");
  }
  function showEnvironment(id, attempt) {
    filters.onEnvironment(id);
    switchView("environments");
    if (attempt) setTargetAttempt(attempt.attempt_id);
  }
  function edit(type, context = {}) {
    setNotice("");
    setError("");
    setEditing({ type, context });
  }
  function close() {
    if (query().get("deliveryAction") === "attempt") setFilter("deliveryView", "environments");
    setFilter("deliveryAction", "");
    setEditing(null);
    setError("");
  }
  function saved({ command, payload }) {
    const type = command.slice("delivery.".length);
    close();
    if (type === "draft" || type === "record") {
      switchView("handoffs");
      if (filters.recipient && filters.recipient !== payload.recipient) filters.onRecipient("");
    }
    if (type === "attempt" || type === "observe") showEnvironment(payload.environment_id);
    if (payload.scope && itemId && !payload.scope.some(row => row.item_id === itemId)) setFilter("deliveryItem", "");
    if (type === "environment" && !payload.retired && (view === "environments" || editing?.type === "attempt")) {
      showEnvironment(payload.environment_id);
      if (editing?.type === "attempt") edit("attempt", { ...editing.context, environmentId: payload.environment_id });
    }
    setNotice(type === "environment" && !editing && query().get("deliveryView") === "environments"
      ? "已儲存環境。若需關聯交付，請從原交付卡選擇「記錄部署」。" : messages[type]);
    setVersion(n => n + 1);
  }
  function remember(operation) {
    if (operation) sessionStorage.setItem(key, JSON.stringify(operation));
    else sessionStorage.removeItem(key);
    setPending(operation);
  }
  async function execute(operation, recover) {
    if (lock.current || !canPlan) return;
    lock.current = true;
    setBusy(true);
    setError("");
    setNotice("");
    try {
      remember(operation);
      const endpoint = url + "/delivery/operations/" + operation.id;
      let response = recover ? await fetch(endpoint) : null;
      const sending = !response || response.status === 404;
      if (sending) response = await fetch(endpoint, { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(operation.body) });
      const receipt = await response.json();
      const scoped = receipt?.product_id === product.id && receipt.operation_id === operation.id && Number.isInteger(receipt.revision);
      const accepted = receipt.accepted === true && receipt.status === 200 && receipt.revision === operation.body.expected_revision + 1;
      const refused = receipt.accepted === false && [400,404,409].includes(receipt.status) && typeof receipt.error === "string";
      if (scoped && (accepted || refused) && response.status === (sending ? receipt.status : 200)) {
        remember(null);
        if (refused) setError(receipt.error);
        else saved(operation.body);
      } else if (sending && [400,403,404,409].includes(response.status) && typeof receipt.error === "string" && !("accepted" in receipt || "product_id" in receipt || "operation_id" in receipt)) {
        remember(null);
        setError(receipt.error);
      } else throw new Error();
    } catch { setError("尚未確認交付操作結果。請查回原操作。"); }
    finally { lock.current = false; setBusy(false); }
  }
  const items = withItemLabels(backlog.data?.items || []);
  const card = items.find(i => i.id === itemId);
  const ready = model.data && backlog.data;
  const loadError = model.error || backlog.error || item.error || (ready && itemId && !card ? "在此產品找不到指定的需求。" : "");
  const reload = () => setVersion(n => n + 1);
  const locked = busy || Boolean(pending);
  const feedback = <>
    {error && <p role="alert">{pending ? error : errors[error] || "無法儲存，請檢查內容或重新讀取紀錄。"}</p>}
    {pending && !busy && <div className="delivery-warning">
      <p>有一筆交付操作待確認。請先查回結果。</p>
      {canPlan ? <button onClick={() => execute(pending, true)}>查回並重送原交付操作</button> : <p>目前為唯讀模式，無法重送。</p>}
    </div>}
    {error && !pending && <button onClick={() => { close(); reload(); }}>放棄本次編輯並重新讀取</button>}
  </>;
  const editorOpen = editing && canPlan && ready && !loadError && (!itemId || item.data);
  const notDeployable = editing?.type === "attempt" && !editing.context.handoff && !editing.context.attempt &&
    itemId && model.data?.applicability[itemId] === false;
  const needsEnvironment = editing?.type === "attempt" && !notDeployable && !model.data?.environments.some(e => !e.retired);
  const type = needsEnvironment ? "environment" : editing?.type;
  const context = editing?.context;
  const title = type === "environment" && !needsEnvironment && context.environmentId ? "編輯環境" :
    type === "attempt" && context.mode ? titles[context.mode] : titles[type];
  const pane = { model: labelled, items, itemId, flows: backlog.data?.flows, evidence: item.data, edit: canPlan && !locked ? edit : null };
  return <div className="delivery">
    <div className="bar">
      <div><h1>交付追蹤</h1>
        <p className="delivery-intro">追蹤誰收到哪些成果，以及各環境實際使用的版本。</p></div>
      <div className="row">
        {items.length > 0 && <button onClick={() => setPicking(true)}>
          <Icon name="search" size={16}/>{itemId ? "切換需求" : "依需求查看"}</button>}
        {itemId && <a className="action-link" href={deliveryHref("")}>整個產品</a>}
        <button className="icon-button" aria-label="重新讀取交付紀錄" disabled={locked} onClick={reload}><Icon name="refresh"/></button>
      </div>
    </div>
    {picking && <Dialog title="選擇需求" onDismiss={() => setPicking(false)}>
      <CardPicker items={items} selected={itemId}/>
    </Dialog>}
    {editorOpen ? <Dialog key={type} title={title} locked={locked} confirmEdits onDismiss={close}>
      {needsEnvironment && <p className="delivery-warning">請先新增目標環境，儲存後會接著填寫部署紀錄。</p>}
      <fieldset className="delivery-edit" disabled={locked}>
        {notDeployable ? <p role="alert">這項需求已設定為不需要部署。如需變更，請到「設定」編輯部署設定。</p> :
        <DeliveryEditor type={type} model={labelled} items={items} itemId={itemId}
          context={needsEnvironment ? {} : { recipient: filters.recipient, ...(type === "attempt" && { environmentId: filters.environment }), ...context }}
          submit={(action, payload) => !locked && execute({ id: crypto.randomUUID(),
            body: { expected_revision: model.data.revision, command: "delivery." + action, payload } }, false)}/>}
      </fieldset>
      {feedback}
    </Dialog> : feedback}
    {notice && <p className="delivery-notice" role="status"><Icon name="done" size={16}/> {notice}</p>}
    {loadError ? <p role="alert">{loadError} <button onClick={reload}>重新讀取</button></p> :
      !ready || (itemId && !item.data) ? <p role="status">讀取交付紀錄…</p> : <>
        {card && <ItemSummary card={card} board={backlog.data} evidence={item.data} environment={environment}
          recipient={filters.recipient} openEnvironments={view !== "environments" && (() => switchView("environments"))}/>}
        <nav aria-label="交付檢視" className="delivery-nav">
          {Object.entries(views).map(([key, label]) =>
            <button key={key} aria-current={view === key ? "page" : undefined} onClick={() => switchView(key)}>
              {key === "settings" && <Icon name="settings" size={16}/>}{label}</button>)}
        </nav>
        {view === "handoffs" && <Handoffs {...pane} filters={filters} showEnvironment={showEnvironment}/>}
        {view === "environments" && <Environments {...pane} environment={environment} choose={showEnvironment} targetAttempt={targetAttempt}/>}
        {view === "settings" && <DeliverySettings {...pane}/>}
      </>}
  </div>;
}
