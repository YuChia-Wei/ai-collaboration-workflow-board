import React, { useEffect, useState } from "react";
import { PbiWorkflows } from "../../workflows/WorkflowBoard.jsx";

const coverages = { unknown: "尚未確認", complete: "完整", partial: "部分", stale: "過期" };

export function ProductCatalog({ product, canPlan, embedded = false }) {
  const url = "/api/local/products/" + product.id + "/catalog";
  const [catalog, setCatalog] = useState(null);
  const [error, setError] = useState("");
  const [pending, setPending] = useState(null);
  const [busy, setBusy] = useState(false);
  const [refresh, setRefresh] = useState(0);
  const [groupBy, setGroupBy] = useState("auto");
  const params = new URLSearchParams(location.search);
  const [selected, setSelected] = useState(() => [params.get("repo"), params.get("issue")]);
  const [history, setHistory] = useState(null);
  useEffect(() => {
    const controller = new AbortController();
    fetch(url, {signal: controller.signal}).then(async r => {
      if (!r.ok) throw new Error("讀取來源觀察失敗。");
      setCatalog(await r.json());
    }).catch(e => { if (!controller.signal.aborted) setError(e.message); });
    return () => controller.abort();
  }, [url, refresh]);
  const current = catalog?.pbis.find(p => p.repository_id === selected[0] && p.issue_id === selected[1]);
  useEffect(() => {
    setHistory(null);
    if (current || !selected[0]) return;
    const c = new AbortController();
    fetch("/api/local/products/" + product.id + "/planning", {signal: c.signal}).then(async r => {
      if (!r.ok) throw new Error("無法讀取關聯歷史。");
      const board = await r.json();
      const prior = board.workflows.flatMap(w => w.history || []).flatMap(event => event.pbis || [])
        .find(p => p.repository_id === selected[0] && p.issue_id === selected[1]);
      setHistory(prior || false);
    }).catch(e => { if (!c.signal.aborted) setError(e.message); });
    return () => c.abort();
  }, [product.id, current, selected]);
  function select(pbi) {
    const u = new URL(location.href);
    u.searchParams.set("board", "catalog");
    u.searchParams.set("repo", pbi.repository_id);
    u.searchParams.set("issue", pbi.issue_id);
    if (embedded) { location.assign(u); return; }
    window.history.replaceState(null, "", u);
    setSelected([pbi.repository_id,pbi.issue_id]);
  }
  async function send(operation, recover = false) {
    setBusy(true);
    setError("");
    setPending(operation);
    try {
      const operationUrl = url + "/operations/" + operation.id;
      let response = recover ? await fetch(operationUrl) : null;
      if (response?.status === 404) {
        const missing = await response.json();
        if (missing.error !== "operation_unknown") throw new Error("無法確認原操作。");
        response = null;
      }
      if (!response) response = await fetch(operationUrl, {method:"PUT",
        headers:{"Content-Type":"application/json"},body:JSON.stringify(operation.body)});
      const result = await response.json();
      if (result.productId !== product.id || result.operationId !== operation.id || typeof result.accepted !== "boolean") {
        if ([400,403,409].includes(response.status) && result.error && !("accepted" in result)) {
          setPending(null); setError(result.error); return;
        }
        throw new Error("結果未確認，請重送原操作。");
      }
      setPending(null);
      if (!result.accepted) setError(result.error);
      setRefresh(n=>n+1);
    } catch (e) { setError(e.message); }
    finally { setBusy(false); }
  }
  const groups = Map.groupBy(catalog?.pbis || [], p => groupBy === "issue" ? p.issue_state :
    groupBy === "project" ? p.project_status ?? "未設定" : p.project_status ?? p.issue_state);
  const detail = current || history;
  return <section aria-label="外部工作項目觀察">
    {embedded ? <h2>外部工作項目</h2> : <h1>來源觀察</h1>}
    {error && <p role="alert">{error}</p>}
    {catalog && <>
      <p>涵蓋範圍 · {coverages[catalog.coverage]}　{catalog.observed_at || "尚無觀察時間"}</p>
      {catalog.pbis.length > 0 && <label>外部項目分組<select value={groupBy} onChange={e=>setGroupBy(e.target.value)}>
        <option value="auto">自動分組</option><option value="project">Project 狀態</option><option value="issue">Issue 狀態</option>
      </select></label>}
      {!catalog.pbis.length && catalog.coverage === "complete" && <p>已確認沒有外部工作項目。</p>}
      {[...groups].map(([status, items]) => <section key={status}><h2>{status}</h2>{items.map(p =>
        <button key={JSON.stringify([p.repository_id,p.issue_id])} onClick={()=>select(p)}>{p.repository_id} #{p.number}　{p.title}</button>)}</section>)}
      {selected[0] && (detail ? <section><h2>{detail.title}</h2>
        <p>{current ? "目前觀察" : "歷史選取快照"} · {detail.repository_id} · {detail.source_version}</p>
        <PbiWorkflows product={product} item={detail} canPlan={canPlan && !!current}/>
      </section> : history === false && <p>此產品查無該工作項目。</p>)}
      {canPlan && !embedded && <label>載入觀察 JSON<input type="file" accept="application/json,.json" disabled={busy || !!pending}
        onChange={async e => { const file = e.target.files[0]; if (!file) return;
          try { const observed = JSON.parse(await file.text());
            await send({id:crypto.randomUUID(),body:{expected_revision:catalog.revision,catalog:observed}});
          } catch { setError("無法讀取觀察 JSON。"); }
        }}/></label>}
      {pending && <button disabled={busy} onClick={()=>send(pending,true)}>查詢並恢復原觀察</button>}
    </>}
  </section>;
}
