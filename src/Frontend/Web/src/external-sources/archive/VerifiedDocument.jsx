import React, { useMemo, useState } from "react";
import { SafeMarkdownView, StructuredValueTree, parseJsonWithDiagnostics, parseYamlWithDiagnostics } from "../../records/documentViews.jsx";

export function fileGroup(path) {
  if (/\.(md|markdown|rst|txt)$/i.test(path)) return "文件與報告";
  if (/\.(json|ya?ml)$/i.test(path)) return "結構化紀錄";
  return "其他附件";
}

export function VerifiedDocument({document, onOpen}) {
  const [full, setFull] = useState(false);
  const {path, textContent: text, files} = document;
  const large = text.length > 300000;
  const parsed = useMemo(() => {
    if (large) return null;
    if (/\.json$/i.test(path)) return parseJsonWithDiagnostics(text);
    if (/\.ya?ml$/i.test(path)) return parseYamlWithDiagnostics(text);
    return null;
  }, [path,text,large]);
  if (text.length === 0) return <p>檔案沒有內容。</p>;
  if (large && !full) return <p>檔案超過 300,000 字元，可下載原始檔案或 <button onClick={() => setFull(true)}>查看完整原文</button></p>;
  if (large || !parsed && !/\.(md|markdown)$/i.test(path)) return <pre>{text}</pre>;
  return <>
    {parsed ? <>
      {parsed.ok && <StructuredValueTree value={parsed.value}/>}
      {(!parsed.ok || parsed.warnings.length > 0) && <p role="alert">{[parsed.error,...parsed.warnings].filter(Boolean).join(" · ")}</p>}
    </> : <SafeMarkdownView content={text} linkCtx={{currentDocPath:path, documents:files, onOpenDocument:onOpen}}/>}
    <details open={parsed && (!parsed.ok || parsed.warnings.length > 0)}><summary>完整原文</summary><pre>{text}</pre></details>
  </>;
}
