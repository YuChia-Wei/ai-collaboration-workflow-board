import React, { useEffect, useState } from "react";

function boardLink(id, board, workflow) {
  const query = new URLSearchParams({ board });
  if (workflow) query.set("workflow", workflow);
  return "?" + query + "#" + encodeURIComponent(id);
}

export function ProductOverview({ products }) {
  const [groups, setGroups] = useState([]);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    const abort = new AbortController();
    const signal = abort.signal;
    async function load() {
      setLoading(true);
      setError("");
      setGroups([]);
      let cursor = null;
      const seen = new Set();
      const found = new Map();
      do {
        const params = new URLSearchParams({limit:"100"});
        if (cursor) params.set("cursor", cursor);
        const response = await fetch("/api/local/products?" + params, {signal});
        if (!response.ok) throw new Error("產品目錄讀取中斷，僅顯示已讀取的產品。");
        const page = await response.json();
        for (let offset=0; offset<page.items.length; offset+=8) {
          const batch = await Promise.all(page.items.slice(offset,offset+8).map(async product => {
            try {
              const r = await fetch("/api/local/products/" + product.id + "/overview", {signal});
              if (!r.ok) throw new Error();
              const summary = await r.json();
              if (summary.product_id !== product.id || !Number.isInteger(summary.workflow_count)
                || !Array.isArray(summary.active_workflows) || summary.workflow_count < summary.active_workflows.length)
                throw new Error();
              return {product, count:summary.workflow_count, work:summary.active_workflows};
            } catch { return {product, error:"此產品的工作暫時無法讀取。"}; }
          }));
          if (signal.aborted) return;
          for (const group of batch) found.set(group.product.id,group);
          setGroups([...found.values()]);
        }
        cursor = page.nextCursor;
        if (cursor && seen.has(cursor)) throw new Error("產品目錄分頁未前進。");
        seen.add(cursor);
      } while(cursor);
    }
    load().catch(e=>{if(!signal.aborted)setError(e.message);}).finally(()=>{if(!signal.aborted)setLoading(false);});
    return ()=>abort.abort();
  },[products,attempt]);
  const active = groups.flatMap(({product,work=[]}) => work.map(w=>({product,w})))
    .sort((a,b)=>(b.w.updated_at||"").localeCompare(a.w.updated_at||""));
  const failed = groups.filter(g=>g.error).length;
  const total = groups.reduce((sum,g)=>sum+(g.count??0),0);
  return <section aria-label="跨產品工作總覽"><div className="section-title">
    <h1>產品總覽</h1><button onClick={()=>setAttempt(n=>n+1)}>重新整理</button></div>
    {error && <p role="alert">{error}</p>}
    <p aria-live="polite">{loading ? "讀取各產品中…" : "已讀取 " + (groups.length-failed) + " 個產品"} · 共 {total} 個工作流程 · {active.length} 個執行中</p>
    {failed>0 && <p role="alert">有 {failed} 個產品讀取失敗。統計僅計入已確認的工作。</p>}
    <div className="product-directory">{groups.map(({product,count,work,error:problem}) =>
      <article key={product.id}><h2>{product.name}</h2>
        {problem ? <p role="alert">{problem}</p> : <p>{count} 個工作流程 · {work.length} 個執行中</p>}
        <a href={boardLink(product.id,"scrum")}>Scrum Board</a>{" · "}<a href={boardLink(product.id,"workflows")}>Workflow Board</a>
      </article>)}</div>
    <h2>執行中的工作</h2>
    {active.map(({product,w})=><article key={product.id+"/"+w.workflow_ref.workflow_id}>
      <a href={boardLink(product.id,"workflows",w.workflow_ref.workflow_id)}>{w.title}</a><p>{product.name} · {w.pbi_count} 個關聯項目
      {" · "}{w.blocked_tasks.length} 個受阻任務 · {w.pending_decisions.length} 個待決事項 · {w.updated_at}</p>
      {w.blocked_tasks.map(t=><p key={"task/"+t.id}>受阻任務 · {t.title}</p>)}
      {w.pending_decisions.map(d=><p key={"decision/"+d.id}>待決事項 · {d.title}</p>)}
    </article>)}
    {!loading && !active.length && <p>已讀取的產品中沒有執行中的工作。</p>}
  </section>;
}
