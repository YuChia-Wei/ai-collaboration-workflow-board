import React from "react";
import {FlightArt, Icon, ProductBadge, boardLink} from "../ui.jsx";
import {formatDateTime} from "./api.js";

export async function loadOverview(product, signal) {
  const response = await fetch("/api/local/products/" + encodeURIComponent(product.id) + "/overview", {signal});
  if (!response.ok) throw new Error();
  const summary = await response.json();
  if (summary.product_id !== product.id || !Number.isInteger(summary.workflow_count)
      || !Array.isArray(summary.active_workflows) || summary.workflow_count < summary.active_workflows.length
      || summary.active_workflows.some(w => w.workflow_ref?.project_id !== product.id
        || !w.workflow_ref.workflow_id || !Array.isArray(w.blocked_tasks) || !Array.isArray(w.pending_decisions))) {
    throw new Error();
  }
  return {count: summary.workflow_count, work: summary.active_workflows};
}

export function ProductOverview({directory, onCreate}) {
  const {groups, error, loading, retry} = directory;
  const active = groups.flatMap(({product,work=[]}) => work.map(w=>({product,w})))
    .sort((a,b)=>(b.w.updated_at||"").localeCompare(a.w.updated_at||""));
  const attention = active.filter(({w}) => w.blocked_tasks.length || w.pending_decisions.length);
  const filtered = new URLSearchParams(location.search).get("focus") === "attention";
  const visible = filtered ? attention : active;
  const failed = groups.filter(g=>g.failed).length;
  const total = groups.reduce((sum,g)=>sum+(g.count??0),0);
  const first = !loading && !error && !groups.length;
  const create = onCreate && <button className="primary" onClick={onCreate}><Icon name="plus"/>建立私人產品</button>;
  return <div className="overview" role="region" aria-label="跨產品工作總覽">
    <div className="bar">
      <h1>工作首頁</h1>
      {!first && create}
    </div>
    {error && <p role="alert">{error}</p>}
    {first ? <div className="welcome">
      <FlightArt/>
      <h2>{onCreate ? "建立你的第一個產品" : "還沒有可查閱的產品"}</h2>
      <p>{onCreate ? "先取個名字，就能規劃需求或直接建立工作流。無須先設定 Sprint 或外部來源。" : "此看板目前為唯讀，請由有規劃權限的人建立產品。"}</p>
      {create}
    </div> : <>
      <p className="overview-summary" aria-live="polite">{loading ? "讀取各產品中…" : "已讀取 " + (groups.length-failed) + " 個產品"} · 共 {total} 個工作流 · {active.length} 個執行中</p>
      {failed>0 && <p role="alert">有 {failed} 個產品讀取失敗。統計僅計入已確認的工作流。</p>}
      <div className="overview-grid">
        <div>
          <nav aria-label="工作流篩選" className="overview-tabs">
            <a href="/" aria-current={!filtered ? "page" : undefined}>執行中 <span>{active.length}</span></a>
            <a href="?focus=attention" aria-current={filtered ? "page" : undefined}>有阻礙或待決 <span>{attention.length}</span></a>
          </nav>
          {visible.map(({product,w}) => <a key={product.id+"/"+w.workflow_ref.workflow_id}
            href={boardLink(product.id,"workflows",{workflow:w.workflow_ref.workflow_id})} className="active-work">
            <span>
              <small>{product.name} {directory.isDuplicate(product.name) && product.id.slice(0,8)} · {formatDateTime(w.updated_at)}</small>
              <strong>{w.title}</strong>
              <small>{w.pbi_count} 個關聯項目　{w.blocked_tasks.length} 個受阻任務　{w.pending_decisions.length} 個待決事項</small>
              {w.blocked_tasks.map(t=><span className="attention" key={"task/"+t.id}>受阻任務 · {t.title}</span>)}
              {w.pending_decisions.map(d=><span className="attention" key={"decision/"+d.id}>待決事項 · {d.title}</span>)}
            </span><Icon name="right"/>
          </a>)}
          {!loading && !visible.length && <div className="home-empty"><Icon name="board" size={29}/>
            <h3>{filtered ? "已讀取的工作流中沒有阻礙或待決事項" : "已讀取的產品中沒有執行中的工作流"}</h3>
            {filtered ? <a href="/">查看全部執行中的工作流</a> : <p>從產品目錄進入「工作流」查看草稿，或到「需求看板」整理待辦。</p>}
          </div>}
        </div>
        <div className="product-directory">
          <div className="bar"><h2>產品目錄</h2><button className="icon-button" onClick={retry} disabled={loading} title="重新整理" aria-label="重新整理"><Icon name="refresh"/></button></div>
          {groups.map(({product,count,work,failed:problem}) =>
            <article key={product.id}>
              <h2><ProductBadge id={product.id}/>{product.name}</h2>
              {directory.isDuplicate(product.name) && <small>{product.id}</small>}
              {problem ? <p role="alert">此產品的工作流暫時無法讀取。</p> : <p>{count} 個工作流 · {work.length} 個執行中</p>}
              <div className="board-actions">
                <a className="action-link" href={boardLink(product.id,"scrum")}><Icon name="tree"/>需求看板</a>
                <a className="action-link" href={boardLink(product.id,"workflows")}><Icon name="board"/>工作流</a>
              </div>
            </article>)}
        </div>
      </div>
    </>}
  </div>;
}
