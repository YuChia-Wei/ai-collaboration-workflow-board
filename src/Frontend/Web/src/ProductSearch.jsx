import React, {useEffect, useState} from "react";
import {Dialog, ProductBadge, Icon, boardLink} from "./ui.jsx";
import {fetchProductPlanning, extractNativeId} from "./workflows/api.js";

// Keep the directory, overview and search on the same paginated product boundary.
export function useProducts(loadProduct) {
  const [state, setState] = useState({groups: [], loading: true});
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (loadProduct === null) return;
    const controller = new AbortController();
    const {signal} = controller;
    const groups = new Map();
    const seen = new Set();
    async function load() {
      setState({groups: [], loading: true});
      let cursor;
      do {
        const params = new URLSearchParams({limit: "100"});
        if (cursor) params.set("cursor", cursor);
        const response = await fetch("/api/local/products?" + params, {signal});
        if (!response.ok) throw new Error();
        const page = await response.json();
        for (let i = 0; i < page.items.length; i += 6) {
          const batch = await Promise.all(page.items.slice(i, i + 6).map(async product => {
            try {
              return {product, ...await loadProduct?.(product, signal)};
            } catch {
              return {product, failed: true};
            }
          }));
          if (signal.aborted) return;
          for (const group of batch) groups.set(group.product.id, group);
          setState({groups: [...groups.values()], loading: true});
        }
        cursor = page.nextCursor;
        if (cursor && seen.has(cursor)) throw new Error();
        seen.add(cursor);
      } while (cursor && !signal.aborted);
      if (!signal.aborted) setState({groups: [...groups.values()], loading: false});
    }
    load().catch(() => {
      if (!signal.aborted) setState({groups: [...groups.values()], error: "目錄讀取中斷，僅顯示已讀取的產品。"});
    });
    return () => controller.abort();
  }, [attempt, loadProduct]);
  const counts = new Map();
  for (const {product} of state.groups) counts.set(product.name, (counts.get(product.name) || 0) + 1);
  return {...state, isDuplicate: name => counts.get(name) > 1, retry: () => setAttempt(n => n + 1)};
}

async function searchItems(product, signal) {
  const {workflows, backlog, catalog} = await fetchProductPlanning(product.id, signal);
  return {entries: [
    ...workflows.map(w => ({
      label: "工作流", title: w.title, id: w.workflow_id,
      href: boardLink(product.id, "workflows", {workflow: w.workflow_id})
    })),
    ...backlog.items.map(c => ({
      label: c.kind || "需求", title: c.title, id: extractNativeId(c),
      href: boardLink(product.id, "scrum", {item: extractNativeId(c)})
    })),
    ...catalog.pbis.map(c => ({
      label: "外部觀察", title: c.title, id: c.repository_id + " #" + (c.issue_number ?? c.issue_id),
      href: boardLink(product.id, "catalog", {repo: c.repository_id, issue: c.issue_id})
    }))
  ]};
}

export function ProductSearch({switching, board, onDismiss, onCreate}) {
  const [query, setQuery] = useState("");
  const [limit, setLimit] = useState(30);
  const {groups, loading, error, retry, isDuplicate} = useProducts(switching ? undefined : searchItems);
  const failed = groups.filter(g => g.failed);
  const results = groups.flatMap(({product, entries = []}) =>
    [{title: product.name, label: "產品", href: boardLink(product.id, board)}, ...entries]
      .map(entry => ({...entry, product}))
  ).filter(entry => [entry.title, entry.id, entry.product.name, entry.product.id].some(value =>
    value?.toLowerCase().includes(query.trim().toLowerCase())));
  return <Dialog title={switching ? "切換產品" : "搜尋"} onDismiss={onDismiss}>
    <input type="text" role="searchbox" aria-label="搜尋關鍵字" value={query}
      placeholder={switching ? "輸入產品名稱" : "搜尋產品、工作流、需求或編號"}
      onChange={e => {setQuery(e.target.value); setLimit(30);}}/>
    {(error || failed.length > 0) && <div role="alert">
      {error}{failed.length > 0 && "部分內容未能讀取：" + failed.map(g => g.product.name).join("、")}
      <button onClick={retry}>重新讀取</button>
    </div>}
    <div className="search-results">
      {results.slice(0,limit).map(({href, title, id, product, label}) =>
        <a key={href} href={href} onClick={onDismiss}>
          {id ? <Icon name={label === "工作流" ? "board" : "tree"}/> : <ProductBadge id={product.id}/>}
          <span><strong>{title}</strong>{id && <small>{product.name} · {label} · {id}</small>}
            {isDuplicate(product.name) && <small>{product.id}</small>}
          </span>
          <Icon name="right" size={15}/>
        </a>)}
      {limit < results.length && <button onClick={() => setLimit(limit + 30)}>顯示更多結果</button>}
      <p role="status">{loading ? "讀取產品中…" : results.length ? "已找到 " + results.length + " 筆" : "已讀取的資料中沒有符合項目。"}</p>
    </div>
    {switching && onCreate && <button className="primary" onClick={onCreate}><Icon name="plus"/>建立私人產品</button>}
  </Dialog>;
}
