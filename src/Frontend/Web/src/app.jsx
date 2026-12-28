import React, { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import "./board.css";
import { ProductDirectory } from "./product-registry.jsx";
import { ProductWorkspace } from "./ProductWorkspace.jsx";
import { WorkflowOperations } from "./workflows/WorkflowOperations.jsx";

function App() {
  const [pageUrl, setPageUrl] = useState(location.href);
  const selected = new URL(pageUrl).hash.slice(1);
  const [access, setAccess] = useState(null);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    const changed = () => setPageUrl(location.href);
    window.addEventListener("hashchange", changed);
    window.addEventListener("popstate", changed);
    return () => {
      window.removeEventListener("hashchange", changed);
      window.removeEventListener("popstate", changed);
    };
  }, []);
  useEffect(() => {
    const controller = new AbortController();
    setError("");
    fetch("/api/local/access", {signal: controller.signal}).then(async response => {
      if (!response.ok) throw new Error("無法讀取使用權限。");
      setAccess(await response.json());
    }).catch(e => { if (!controller.signal.aborted) setError(e.message); });
    return () => controller.abort();
  }, [attempt]);
  if (!access) return <main>{error ? <div role="alert">{error} <button onClick={()=>setAttempt(n=>n+1)}>重試</button></div> : "載入 Board…"}</main>;
  return <WorkflowOperations>
    <ProductDirectory selectedId={selected} canPlan={access.canPlan}>
      {product => <ProductWorkspace key={product.id} product={product} canPlan={access.canPlan}/>}
    </ProductDirectory>
  </WorkflowOperations>;
}

createRoot(document.getElementById("root")).render(<App />);
