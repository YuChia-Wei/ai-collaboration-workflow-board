import React, { useEffect, useRef, useState } from "react";
import { DeliveryEditor } from "./DeliveryEditor.jsx";
import "./delivery.css";

const query = () => new URLSearchParams(window.location.search);

function deliveryHref(itemId, action) {
  const url = new URL(location.href);
  url.searchParams.set("board", "delivery");
  url.searchParams.set("deliveryItem", itemId);
  if (action) url.searchParams.set("deliveryAction", action);
  else url.searchParams.delete("deliveryAction");
  return url.href;
}

export function DeliveryLink({ itemId, children, action }) {
  return <a href={deliveryHref(itemId, action)}>{children || "查看交付與部署證據"}</a>;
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
      .then(data => { if (!controller.signal.aborted) setResult({ data, error: "", url }); })
      .catch(e => { if (!controller.signal.aborted) setResult({ data: null, error: e.message, url }); });
    return () => controller.abort();
  }, [url, refresh]);
  return url && result.url === url ? result : { data: null, error: "" };
}

function useFilters() {
  const [recipient, setRecipient] = useState(() => query().get("recipient") || "");
  const [environment, setEnvironment] = useState(() => query().get("environment") || "");
  return { recipient, environment,
    onRecipient: v => { setFilter("recipient", v); setRecipient(v); },
    onEnvironment: v => { setFilter("environment", v); setEnvironment(v); },
    search: new URLSearchParams({ ...(recipient && { recipient }), ...(environment && { environment }) }).toString() };
}

function Filters({ model, filters }) {
  const recipients = [...new Set([filters.recipient, model.policy.recipient, ...model.handoffs.map(h => h.recipient)].filter(Boolean))];
  return <div className="row">
    <label>受領對象<select value={filters.recipient} onChange={e => filters.onRecipient(e.target.value)}>
      <option value="">全部對象</option>{recipients.map(r => <option key={r}>{r}</option>)}</select></label>
    <label>環境<select value={filters.environment} onChange={e => filters.onEnvironment(e.target.value)}>
      <option value="">依主要環境</option>{model.environments.map(e => <option key={e.environment_id} value={e.environment_id}>
        {e.name}{e.retired ? "（已停用）" : ""}</option>)}</select></label>
  </div>;
}

export function DeliveryMilestones({ productId, board, kind, canPlan }) {
  const filters = useFilters();
  const base = "/api/local/products/" + productId + "/delivery";
  const [retry, setRetry] = useState(0);
  const model = useResource(base, retry);
  const lanes = useResource(base + "/milestones?" + filters.search, retry);
  if (model.error || lanes.error) return <p role="alert">{model.error || lanes.error} <button onClick={() => setRetry(r => r + 1)}>重讀交付狀態</button></p>;
  if (!model.data || !lanes.data) return <p>讀取交付狀態…</p>;
  const cards = board.items.filter(i => i.kind === kind);
  return <section><h2>交付與部署狀態</h2><Filters model={model.data} filters={filters} />
    {lanes.data.awaiting_observation && <p>有部署嘗試待讀回。最近確認的版本為 {lanes.data.last_observation?.artifact || "未知"}。</p>}
    <div className="lanes">
      {[[ "delivered", "已交付", "draft" ], [ "deployed", "已部署", "attempt" ]].map(([key, label, action]) =>
        <section key={key} onDragOver={e => { if (canPlan) e.preventDefault(); }}
          onDrop={e => { e.preventDefault(); const id = e.dataTransfer.getData("text/plain");
            if (canPlan && cards.some(i => i.id === id)) location.assign(deliveryHref(id, action)); }}>
          <h3>{label}</h3>{cards.filter(i => lanes.data[key].includes(i.id)).map(i =>
            <p key={i.id}><DeliveryLink itemId={i.id}>{i.title}</DeliveryLink></p>)}
        </section>)}
    </div>
  </section>;
}

function ScopeSummaryList({ scope }) {
  return <ul>{scope.map(row => <li key={row.item_id}>
    <strong>{row.title}</strong> · {row.included ? (row.coverage === "full" ? "整項成果" : "部分成果") : "延期"} · {row.outcome}
    <small>（選取版本 {row.source_version}）</small>
  </li>)}</ul>;
}

function Evidence({ handoffs, attempts, observations }) {
  return <section><h3>交付紀錄</h3>{!handoffs.length && <p>尚無交付紀錄。</p>}
    {handoffs.map(h => <details key={h.handoff_id}><summary>{h.recipient || "未指定對象"} · {h.artifact || "未指定產物"} · {h.status === "draft" ? "草案" : "已記錄"}</summary>
      <p>{h.handoff_id} · {h.occurred_at || h.created_at}</p><p>{h.evidence_kind} {h.evidence}</p>
      {h.policy && <p>當時政策 · {h.policy.recipient || "逐次指定受領人"} · {h.policy.evidence_kind} · {h.policy.primary_environment_id || "無主要環境"}</p>}
      <ScopeSummaryList scope={h.scope}/></details>)}
    <h3>部署嘗試</h3>{!attempts.length && <p>尚無部署嘗試。</p>}
    {attempts.map(a => <details key={a.attempt_id}><summary>{a.environment_name} · {a.artifact} · {a.result === "succeeded" ? "成功" : "失敗"}</summary>
      <p>{a.attempt_id} · {a.occurred_at} · {{deploy:"部署",retry:"重試",rollback:"回復"}[a.mode]} {a.previous_id}</p>
      <p>{a.evidence}</p><ScopeSummaryList scope={a.scope}/></details>)}
    <h3>環境讀回</h3>{!observations.length && <p>尚無環境讀回。</p>}
    {observations.map(o => <p key={o.observation_id}>{o.environment_name} · {o.artifact} · {o.occurred_at} · {o.evidence}</p>)}
  </section>;
}

export function ProductDelivery({ product, canPlan }) {
  const url = "/api/local/products/" + product.id;
  const key = "workflow-board/delivery/" + product.id;
  const [version, setVersion] = useState(0);
  const model = useResource(url + "/delivery", version);
  const backlog = useResource(url + "/backlog", version);
  const filters = useFilters();
  const [itemId, setItemId] = useState(() => query().get("deliveryItem") || "");
  const item = useResource(itemId ? url + "/delivery/items/" + encodeURIComponent(itemId) + "?" + filters.search : null, version);
  const [pending, setPending] = useState(() => {
    try { return JSON.parse(sessionStorage.getItem(key)); } catch { return null; }
  });
  const lock = useRef(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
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
      } else if (sending && [400,403,404,409].includes(response.status) && typeof receipt.error === "string" && !("accepted" in receipt || "product_id" in receipt || "operation_id" in receipt)) {
        remember(null);
        setError(receipt.error);
      } else throw new Error();
      setVersion(n => n + 1);
    } catch { setError("尚未確認交付操作結果。請查回原操作。"); }
    finally { lock.current = false; setBusy(false); }
  }
  const loadError = model.error || backlog.error || item.error;
  const activeEnvironment = filters.environment || model.data?.policy.primary_environment_id;
  return <section className="delivery"><header><p>{product.name}</p><h1>交付與部署</h1></header>
    {(loadError || error) && <p role="alert">{loadError || error}</p>}
    {loadError && <button onClick={() => setVersion(n => n + 1)}>重新讀取</button>}
    {model.data && backlog.data && <>
      <p>交付修訂 {model.data.revision} · 政策證據 {model.data.policy.evidence_kind} · 預設對象 {model.data.policy.recipient || "逐次指定"}</p>
      <Filters model={model.data} filters={filters} />
      <label>查看待辦<select value={itemId} onChange={e => { setFilter("deliveryItem", e.target.value); setItemId(e.target.value); }}>
        <option value="">整個產品</option>{backlog.data.items.map(i => <option key={i.id} value={i.id}>{i.title}</option>)}</select></label>
      {item.data && <section aria-label="待辦交付狀態"><h2>待辦交付狀態</h2>
        <p>{item.data.delivered ? "整項已交付" : item.data.partial ? "部分成果已交付" : "尚無已交付成果"}</p>
        <p>{!item.data.deployable ? "部署不適用" : item.data.awaiting_observation ? "部署結果待環境讀回" :
          item.data.deployed ? "已部署" : item.data.partial_deployment ? "部分成果已部署" : "尚無確認部署證據"}</p>
        <p>最近環境讀回 · {item.data.last_observation ? item.data.last_observation.artifact + " · " + item.data.last_observation.occurred_at : "未知"}</p>
      </section>}
      {pending && canPlan && <button disabled={busy} onClick={() => execute(pending, true)}>查回並重送原交付操作</button>}
      {canPlan && <fieldset disabled={busy || Boolean(pending)}><DeliveryEditor model={model.data} items={backlog.data.items}
        itemId={itemId} initialType={query().get("deliveryAction")} submit={(type, payload) => !pending && execute({ id: crypto.randomUUID(),
          body: { expected_revision: model.data.revision, command: "delivery." + type, payload } }, false)} /></fieldset>}
      {itemId ? item.data && <Evidence {...item.data}/> :
        <Evidence handoffs={model.data.handoffs.filter(h => !filters.recipient || h.recipient === filters.recipient)}
          attempts={model.data.attempts.filter(a => !activeEnvironment || a.environment_id === activeEnvironment).toSorted((a,b) => b.occurred_at.localeCompare(a.occurred_at))}
          observations={model.data.observations.filter(o => !activeEnvironment || o.environment_id === activeEnvironment).toSorted((a,b) => b.occurred_at.localeCompare(a.occurred_at))}/>}
    </>}
  </section>;
}
