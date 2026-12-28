import React, {useEffect, useState} from "react";
import {SafeMarkdownView, extractTrustedRepoCommit, parseJsonWithDiagnostics, parseYamlWithDiagnostics,
  StructuredValueTree} from "../../records/documentViews.jsx";
import {FixedWorkflow,Summary} from "./FixedWorkflow.jsx";
import "./fixedCatalog.css";

const base = "/api/local/source-catalog/";
const pageSize=30;
async function load(path, params, signal) {
  const r = await fetch(base + path + "?" + new URLSearchParams(params), {signal});
  const data = await r.json();
  if (!r.ok) throw new Error(data.error || "讀取來源目錄失敗");
  return data;
}

export function FixedCatalog() {
  const [status,setStatus] = useState(null), [page,setPage] = useState(null), [error,setError] = useState("");
  const [filter,setFilter] = useState({q:"",status:"",kind:"",skill:"",source:""});
  const [offset,setOffset] = useState(0), [detail,setDetail] = useState(null), [doc,setDoc] = useState(null);
  const [selection,select] = useState(null), [document,selectDocument] = useState(null);
  const [refresh,setRefresh] = useState(0);
  const [raw,setRaw] = useState(false);
  const [section,setSection] = useState("overview"), [expansion,setExpansion] = useState(0);
  useEffect(()=>{
    const c = new AbortController();
    setStatus(null); setError("");
    load("status",{},c.signal).then(data=>{if(!c.signal.aborted)setStatus(data);}).catch(e=>{if(!c.signal.aborted)setError(e.message);});
    return ()=>c.abort();
  },[refresh]);
  useEffect(()=>{
    if (!status?.available) return;
    const c = new AbortController(); setPage(null); setError("");
    load("workflows",{...filter,offset,limit:pageSize},c.signal).then(p=>{
      if(c.signal.aborted)return;
      if(p.dataset!==status.dataset)throw new Error("資料集已更新，請重新讀取目錄。");
      setPage(p);
    }).catch(e=>{if(!c.signal.aborted)setError(e.message);});
    return ()=>c.abort();
  },[status,filter,offset]);
  useEffect(()=>{
    setDetail(null); selectDocument(null); setSection("overview"); setError("");
    if(!selection)return;
    const c = new AbortController();
    load("workflow",selection,c.signal).then(data=>{
      if(c.signal.aborted)return;
      if(data.dataset!==selection.dataset || (data.source?.repo ?? data.source_repo)!==selection.source || data.id!==selection.workflow)
        throw new Error("工作回應與選取的來源版本不符。");
      setDetail(data);
    }).catch(e=>{if(!c.signal.aborted)setError(e.message);});
    return ()=>c.abort();
  },[selection]);
  useEffect(()=>{
    setDoc(null); setRaw(false); setExpansion(0); setError("");
    if(!document)return;
    const c=new AbortController();
    load("document",{...selection,...document},c.signal).then(async data=>{
      const expectedHash = String(document.hash || "").replace(/^sha256:/i,"").toLowerCase();
      if(data.dataset!==selection.dataset || data.source!==selection.source || data.workflow!==selection.workflow ||
        data.doc_id!==document.doc || data.revision!==document.revision || data.hash !== "sha256:"+expectedHash)
        throw new Error("文件回應與選定版本不符。");
      if(typeof data.content_base64 !== "string")throw new Error("所選修訂缺少可核對的原文。");
      const bytes=Uint8Array.from(atob(data.content_base64),ch=>ch.charCodeAt(0));
      const digest=await crypto.subtle.digest("SHA-256",bytes);
      if(Array.from(new Uint8Array(digest),b=>b.toString(16).padStart(2,"0")).join("")!==expectedHash)
        throw new Error("文件雜湊不符。");
      data.content=data.is_utf8 ? new TextDecoder("utf-8",{fatal:true}).decode(bytes) : null;
      if(!c.signal.aborted)setDoc(data);
    }).catch(e=>{if(!c.signal.aborted)setError(e.message);});
    return ()=>c.abort();
  },[document,selection]);
  const docs=Object.values(detail?.documents || {}).map(d=>({...d,path:d.source_path}));
  const format=(doc?.source_path || doc?.name || "").split(".").pop().toLowerCase();
  const content=doc?.content ?? "";
  const parsed=!raw && content.length<=300000 && ["json","yaml","yml"].includes(format)
    ? (format==="json" ? parseJsonWithDiagnostics(content) : parseYamlWithDiagnostics(content)) : null;
  return <section className="fixed-catalog"><h1>固定來源目錄</h1>
    <button onClick={()=>{select(null);setRefresh(n=>n+1);}}>重新讀取目錄</button>
    {error && <p role="alert">{error}</p>}
    {status && !status.available && <p>{status.configured ? "目前無法驗證來源資料集" : "尚未設定本機來源資料集"} · {status.reason || status.state}</p>}
    {status?.available && <>
      <p>{status.workflow_count} 個工作 · {status.document_count} 份文件 · 版本 <code>{status.dataset}</code></p>
      <details><summary>來源與版本資訊</summary><p>來源 {status.sources?.join("、") || "未記錄"}</p>
        <p>來源 commit <code>{status.source_commit}</code> · Manifest SHA-256 <code>{status.manifest_hash}</code></p>
        <p>{status.projection_available ? "可查詢來源投影" : "投影缺漏，可查閱已保存原文"}</p></details>
      <form onSubmit={e=>{e.preventDefault(); setOffset(0); select(null); setFilter(Object.fromEntries(new FormData(e.currentTarget)));}}>
        {[["q","搜尋"],["status","狀態"],["kind","類型"],["skill","負責 skill"],["source","來源"]].map(([key,label])=>
          <label key={key}>{label}<input name={key} /></label>)}<button>套用篩選</button></form>
      {page && <><p role="status">{page.total ? "符合 "+page.total+" 筆，顯示第 "+(offset+1)+" 至 "+(offset+page.items.length)+" 筆" : "沒有符合條件的工作"}</p><ul aria-label="來源工作清單">{page.items.map(w=><li key={JSON.stringify([w.source?.repo || w.source_repo,w.id])}>
        <button onClick={()=>select({dataset:page.dataset,source:w.source_repo || w.source?.repo || w.source,workflow:w.id})}>{w.title || w.id}</button>
        <Summary workflow={w}/></li>)}</ul>
        {offset>0 && <button onClick={()=>{select(null);setOffset(Math.max(0,offset-pageSize));}}>上一頁</button>}
        {page.has_more && <button onClick={()=>{select(null);setOffset(offset+page.items.length);}}>下一頁</button>}</>}
    </>}
    {detail && <FixedWorkflow workflow={detail} documents={docs} section={section} selectedRevision={document}
      onSection={key=>{setSection(key);selectDocument(null);}}
      openDocument={(d,v)=>selectDocument({doc:d.id,revision:v.revision,hash:v.hash})}/>}
    {section==="documents" && doc && <article aria-label="已核對文件"><h2>{doc.name || doc.doc_id || "文件原文"}</h2>
      <p>{doc.source_path} · 第 {doc.revision} 版 · {doc.hash}</p>
      {doc.content_base64 != null && <button onClick={()=>{
        const blob=new Blob([Uint8Array.from(atob(doc.content_base64),c=>c.charCodeAt(0))]);
        const url=URL.createObjectURL(blob); const a=window.document.createElement("a"); a.href=url;
        a.download=(doc.source_path || doc.name || doc.id).split("/").at(-1); a.click(); setTimeout(()=>URL.revokeObjectURL(url),500);
      }}>下載已核對原檔</button>}
      {doc.content == null ? <p>附件索引或二進位內容</p> : !content.length ? <p>沒有內容</p> :
      <><button onClick={()=>setRaw(!raw)}>{raw ? "閱讀模式" : "查看完整原文"}</button>
        {raw ? <pre>{content}</pre> : content.length>300000 ? <p>文件超過閱讀模式上限，可以查看完整原文或下載。</p>
        : ["md","markdown"].includes(format) ? <SafeMarkdownView content={content} linkCtx={{currentDocPath:doc.source_path,documents:docs,
          trustedRepo:extractTrustedRepoCommit(detail),onOpenDocument:d=>{const v=d.revisions?.at(-1);
            if(v)selectDocument({doc:d.id,revision:v.revision,hash:v.hash});}}}/>
        : parsed?.ok ? <>{parsed.warnings?.map((s,i)=><p key={i} role="alert">{s}</p>)}
          <StructuredValueTree value={parsed.value} maxDepth={5+3*expansion} maxNodes={120+200*expansion}/>
          <button onClick={()=>setExpansion(n=>n+1)}>繼續展開結構</button>
          {parsed.warnings?.length>0 && <pre>{content}</pre>}</>
        : <>{parsed?.error && <p>{parsed.error}</p>}<pre>{content}</pre></>}
      </>}
    </article>}
  </section>;
}
