import React from "react";
import { categorizeDocument } from "../../records/recordModels.js";
import { extractTrustedRepoCommit, sanitizeSafeExternalUrl } from "../../records/documentViews.jsx";

const missing = "未記錄";
const rows = collection => Array.isArray(collection) ? collection : Object.values(collection || {});
const labels = {
  id:"識別", task_id:"任務 ID", action:"動作", text:"內容", message:"訊息", title:"標題",
  reason:"原因", result:"結果", outcome:"結果狀態", result_summary:"結果摘要", finding_status:"發現狀態",
  dependencies:"相依任務", evidence_ids:"證據識別", command:"紀錄的命令", environment:"環境",
  source_commit:"來源 commit", created_at:"建立時間", updated_at:"更新時間", at:"時間",
  name:"名稱", owner_skill:"負責 skill", status:"狀態", source_status:"原始狀態",
  next_step:"下一步", next_owner:"接手人", blockers:"阻礙", failures:"失敗紀錄", limitations:"限制",
  model:"來源宣告的模型", reasoning_effort:"來源宣告的推理強度", workflow_id:"工作 ID",
  source_path:"來源路徑", source_document_id:"來源文件", source_url:"來源連結",
  url:"連結", template_source:"範本來源", template_version:"範本版本", projection_basis:"投影依據",
  identity_basis:"身分識別依據", deferred_reason:"延期原因", resume_condition:"恢復條件"
};

function rawStatus(item) {
  return item.source_status ?? item.status ?? missing;
}
export function taskSummary(workflow) {
  const tasks = rows(workflow.steps || workflow.tasks).filter(task=>task && typeof task==="object");
  const counts=workflow.task_counts;
  const done=counts ? Number(counts.completed || 0)+Number(counts.done || 0) :
    tasks.filter(t=>["done","completed"].includes(rawStatus(t))).length;
  const total=workflow.task_count ?? tasks.length;
  const unparsed=workflow.unparsed_task_count ?? workflow.unparsed_task_documents?.length ?? 0;
  return {done,total,unparsed};
}
export function Summary({workflow:w}) {
  const {done,total,unparsed}=taskSummary(w);
  const state=rawStatus(w);
  return <div className="fixed-summary">
    <span>固定來源快照</span><span>ID {w.id}</span><span>原始狀態 {state}{state==="done" && "（歷史狀態）"}</span>
    {w.mapped_status && <span>對應狀態 {w.mapped_status}</span>}
    <span>類型 {w.workflow_kind || missing}</span><span>負責 skill {w.owner_skill || missing}</span>
    <span>任務完成 {done}/{total}{unparsed>0 && "（僅計已辨識任務）"}</span><span>文件 {w.document_count ?? 0}</span>
  </div>;
}

export const sections={overview:"概覽",tasks:"任務",documents:"文件",logs:"日誌",handoffs:"交接",evidence:"證據"};
const groups={report:"文件報告",structured:"結構化工作紀錄",attachment:"其他附件"};

export function FixedWorkflow({workflow:w,documents,section,onSection,openDocument,selectedRevision}) {
  const source=w.source || {};
  const trusted=extractTrustedRepoCommit(w);
  function openLatest(doc) {
    const revision=doc.revisions?.at(-1);
    if(revision) { onSection("documents"); openDocument(doc,revision); }
  }
  function link(value, display=value) {
    if(typeof value!=="string" || !value) return null;
    const local=documents.find(d=>d.id===value || d.source_path===value || d.name===value);
    if(local && !local.binary_reference) return <button onClick={()=>openLatest(local)}>{display}</button>;
    let url=sanitizeSafeExternalUrl(local?.source_url || value);
    if(!url && trusted && !/[:?#\\]/.test(value)) {
      const parts=value.split("/");
      if(parts.every(part=>part && ![".",".."].includes(part)))
        url=trusted.repoBase+"/blob/"+trusted.commit+"/"+parts.map(encodeURIComponent).join("/");
    }
    return url ? <a href={url} target="_blank" rel="noopener noreferrer">{display}</a> : <code>{display}</code>;
  }
  function renderValue(value,key="") {
    if(value==null || value==="") return missing;
    if(Array.isArray(value)) return value.length ?
      <ul>{value.map((item,i)=><li key={i}>{renderValue(item,key)}</li>)}</ul> : "無";
    if(typeof value==="object") return <dl className="fixed-fields">{Object.entries(value).map(([k,v])=>
      <React.Fragment key={k}><dt>{labels[k] || k}</dt><dd>{renderValue(v,k)}</dd></React.Fragment>)}</dl>;
    if(typeof value==="string" && (["path","source_path","source_document_id","document_id","source_url","url","entrypoint","locator"].includes(key) || /^https?:\/\//i.test(value)))
      return link(value);
    return String(value);
  }
  function sectionRecords(collection,empty) {
    const entries=rows(collection);
    return entries.length ? <ul>{entries.map((record,index)=><li key={index}>{renderValue(record)}</li>)}</ul> : <p>{empty}</p>;
  }
  function relatedDocuments(category) {
    const related=documents.filter(doc=>doc.category===category);
    return related.length>0 && <ul>{related.map(d=><li key={d.id}>{link(d.id,d.source_path || d.name || d.id)}</li>)}</ul>;
  }
  const steps=rows(w.steps || w.tasks);
  return <section aria-label="來源工作詳情">
    <h2>{w.title || w.id}</h2>
    <Summary workflow={w}/>
    <nav aria-label="來源工作內容">{Object.entries(sections).map(([key,text])=>
      <button key={key} aria-pressed={section===key} onClick={()=>onSection(key)}>{text}</button>)}</nav>
    <section aria-label={sections[section]}>
      {section==="overview" && <>
        <p>{w.goal || "來源未記錄目標"}</p>
        {w.projection_missing && <p>此版本缺少投影，可從文件讀取保存的原文。</p>}
        <dl className="fixed-fields">{Object.entries({
          "來源":source.repo || w.source_repo, "版本":source.commit || w.source_commit, "來源路徑":link(source.path),
          "入口":link(w.entrypoint || source.entrypoint), "定位檔":link(source.locator || w.locator),
          "原始建立時間":w.created_at,"原始更新時間":w.updated_at,
          "下一步":w.next_action && renderValue(w.next_action),"來源明列的工作":w.work_items && renderValue(w.work_items),
          "文件提到的工作":w.referenced_work_items && renderValue(w.referenced_work_items),
          "完成範圍":renderValue(w.completion_scope), "來源驗證狀態":renderValue(w.verification_state)
        }).map(([label,value])=><React.Fragment key={label}><dt>{label}</dt><dd>{value ?? missing}</dd></React.Fragment>)}</dl>
        {w.projection_notes?.length>0 && sectionRecords(w.projection_notes,"")}
      </>}
      {section==="tasks" && <>
        {steps.length===0 && <p>沒有已辨識任務</p>}
        {steps.map((task,i)=><article key={task.id || task.task_id || i}>
          <h3>{task.title || task.name || task.id || task.task_id}</h3>
          <p>原始狀態 {rawStatus(task)}{rawStatus(task)==="done" && "（歷史狀態）"}</p>
          {renderValue(task)}
        </article>)}
        {taskSummary(w).unparsed>0 && <><h3>未解析任務</h3><p>只計入已辨識任務，以下保留來源定位。</p>
          <ul>{rows(w.unparsed_task_documents).map((t,i)=><li key={i}>
            {typeof t==="string" ? link(t) : <>{link(t.id || t.source_path || t.name,t.name || t.id || t.source_path)} {t.reason}</>}</li>)}</ul></>}
      </>}
      {section==="documents" && <>
        {!documents.length && <p>沒有文件索引</p>}
        {Object.entries(groups).map(([group,title])=>{
          const grouped=documents.filter(d=>categorizeDocument(d.kind,d.source_path,d)===group);
          return grouped.length>0 && <section key={group}><h3>{title}</h3><ul>
            {grouped.map(d=><li key={d.id}><strong>{d.name || d.id}</strong> <code>{d.source_path || missing}</code>
              {d.binary_reference ? <div>外部二進位附件索引 · 原件在來源儲存庫
                {d.size_bytes!=null && <span> · {d.size_bytes} bytes</span>} {(d.source_hash || d.revisions?.at(-1)?.hash) && <code>{d.source_hash || d.revisions.at(-1).hash}</code>}
                {d.source_url && link(d.source_url,"開啟來源原件")}</div> :
              (d.revisions || []).map(v=><button key={v.revision} aria-pressed={selectedRevision?.doc===d.id && selectedRevision?.revision===v.revision}
                onClick={()=>openDocument(d,v)}>閱讀第 {v.revision} 版</button>)}</li>)}
          </ul></section>;
        })}
      </>}
      {["logs","handoffs","evidence"].includes(section) && <>
        {sectionRecords(w[section],"來源未登錄"+sections[section])}
        {relatedDocuments(({logs:"log",handoffs:"handoff",evidence:"evidence"})[section])}
      </>}
    </section>
  </section>;
}
