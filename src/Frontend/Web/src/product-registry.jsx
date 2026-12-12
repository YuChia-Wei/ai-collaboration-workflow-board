import React, { useEffect, useLayoutEffect, useState } from "react";
import { ProductOverview, loadOverview } from "./workflows/ProductOverview.jsx";
import { ProductSearch, useProducts } from "./ProductSearch.jsx";
import { sections, currentSection } from "./ProductWorkspace.jsx";
import { useWorkflowOperations } from "./workflows/WorkflowOperations.jsx";
import { Dialog, Icon, Logo, ProductBadge, boardLink } from "./ui.jsx";

const productsUrl = "/api/local/products";
const messages = {
  product_already_exists: "產品識別碼已經使用。",
  product_not_found: "找不到指定的產品。",
  revision_conflict: "產品已更新，請核對最新名稱及修訂再送出。",
  operation_payload_conflict: "這個操作識別碼已用於不同請求。",
};

async function read(url, signal) {
  const response = await fetch(url, { signal });
  if (!response.ok) {
    const problem = await response.json().catch(() => ({}));
    throw new Error(
      messages[problem.error] || problem.error || "讀取產品資料失敗。",
    );
  }
  return response.json();
}

function validReceipt(value, command) {
  return (
    value?.productId === command.id &&
    value.operationId === command.body.operationId &&
    Number.isInteger(value.revision) &&
    value.revision >= 0 &&
    ((value.accepted === false && typeof value.error === "string") ||
      (value.accepted === true &&
        value.product?.id === command.id &&
        value.product.name === command.body.name &&
        value.product.revision === value.revision &&
        value.revision === command.body.expectedRevision + 1))
  );
}

async function submit(command, recover) {
  const resource = productsUrl + "/" + command.id;
  if (recover) {
    const lookup = await fetch(
      resource + "/operations/" + command.body.operationId,
    );
    if (lookup.ok) {
      const receipt = await lookup.json();
      if (!validReceipt(receipt, command))
        throw new Error("操作回條與產品不符。");
      return receipt;
    }
    if (lookup.status !== 404) throw new Error("尚未能確認操作結果。");
  }
  const response = await fetch(resource + (command.rename ? "/name" : ""), {
    method: "PUT",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(command.body),
  });
  const data = await response.json().catch(() => ({}));
  if (
    validReceipt(data, command) &&
    (data.accepted
      ? response.status === 200
      : [404, 409].includes(response.status))
  )
    return data;
  if (
    [400, 403, 409].includes(response.status) &&
    data &&
    typeof data === "object" &&
    !("productId" in data || "operationId" in data || "accepted" in data)
  ) {
    return { accepted: false, error: data.error || "服務拒絕此操作。" };
  }
  throw new Error("尚未能確認操作結果。");
}

function readRecent(product) {
  try {
    const rows = JSON.parse(sessionStorage.getItem("recent:" + product));
    return Array.isArray(rows) ? rows.slice(0, 3).filter(r =>
      ["workflow","item"].includes(r?.kind) && typeof r.id === "string" && typeof r.title === "string") : [];
  } catch { return []; }
}

function RecentlyOpened({product}) {
  const [rows, setRows] = useState(() => readRecent(product));
  useLayoutEffect(() => {
    const visited = ({detail}) => {
      if (detail.product !== product) return;
      setRows(old => [detail, ...old.filter(r => r.kind !== detail.kind || r.id !== detail.id)].slice(0, 3));
    };
    window.addEventListener("board:visited", visited);
    return () => window.removeEventListener("board:visited", visited);
  }, [product]);
  useEffect(() => {
    try { sessionStorage.setItem("recent:" + product, JSON.stringify(rows)); }
    catch { /* Navigation history remains available in memory. */ }
  }, [product, rows]);
  if (!rows.length) return null;
  return <div className="recent">
    <p className="rail-caption">最近開啟</p>
    {rows.map(({kind, id, title}) => {
      const work = kind === "workflow";
      return <a className="rail-item" key={kind + id} title={title}
        href={boardLink(product, work ? "workflows" : "scrum", {[kind]:id})}>
        <Icon name={work ? "branch" : "tree"} size={16}/><span className="clip">{title}</span>
      </a>;
    })}
  </div>;
}

function Sidebar({product, board, canPlan, open}) {
  function link([id, name, , icon, sub]) {
    return <a key={id} className="rail-item" href={boardLink(product.id, id)}
      aria-label={sub ? name + " " + sub + " Board" : name} aria-current={board === id ? "page" : undefined}>
      <Icon name={icon}/>{name}{sub && <small>{sub}</small>}
    </a>;
  }
  return <>
    <a className="brand" href="/"><Logo/>Workflow Board</a>
    <a className="rail-item" href="/" aria-current={!board ? "page" : undefined}><Icon name="home"/>工作首頁</a>
    <button className="rail-item" onClick={() => open("search")}><Icon name="search"/>搜尋<kbd>Ctrl K</kbd></button>
    {product && <>
      <div className="rail-caption">目前產品</div>
      <button className="product-switch" aria-label={"切換產品 · " + product.name} onClick={() => open("switch")}>
        <ProductBadge id={product.id}/><span className="clip">{product.name}</span><Icon name="switch"/>
      </button>
      <nav aria-label="產品功能">
        {sections.slice(0, 3).map(link)}
        <details open={sections.slice(3).some(([id]) => id === board)}>
          <summary className="rail-item"><Icon name="layers"/>管理與資料<Icon name="down" size={15}/></summary>
          {canPlan && <button className="rail-item" onClick={() => open("rename")}><Icon name="note"/>變更產品名稱</button>}
          {sections.slice(3).map(link)}
        </details>
      </nav>
      <RecentlyOpened key={product.id} product={product.id}/>
    </>}
    <div className="rail-access"><Icon name="user"/><div>本機工作區<small>{canPlan ? "可規劃與編輯" : "唯讀模式"}</small></div></div>
  </>;
}

export function ProductDirectory({ selectedId, canPlan, children }) {
  const [current, setCurrent] = useState(null);
  const [attempt, setAttempt] = useState(0);
  const [selectionError, setSelectionError] = useState("");
  const [operationError, setOperationError] = useState("");
  const [pending, setPending] = useState(null);
  const [submitting, setSubmitting] = useState(false);
  const [name, setName] = useState("");
  const [modal, setModal] = useState("");
  const [created, setCreated] = useState(null);
  const [lastProduct, setLastProduct] = useState(() => {
    try { return sessionStorage.getItem("lastProduct"); }
    catch { return null; }
  });
  const {pendingOp} = useWorkflowOperations();
  const directory = useProducts(selectedId ? null : loadOverview);
  const selected = current?.id === selectedId ? current : null;
  const [board, label] = currentSection();
  const homeProduct = directory.groups.find(g => g.product.id === lastProduct)?.product
    ?? (!directory.loading && directory.groups[0]?.product);
  const product = selectedId ? selected : homeProduct;
  const renaming = modal === "rename";

  useEffect(() => {
    if (!selected) return;
    setLastProduct(selected.id);
    try { sessionStorage.setItem("lastProduct", selected.id); }
    catch { /* Storage is optional. */ }
  }, [selected]);

  function open(next) {
    if (pending || pendingOp) return;
    setOperationError("");
    setName(next === "rename" ? product.name : "");
    setModal(next);
  }
  function dismiss() { open(""); }

  useEffect(() => {
    setSelectionError("");
    if (!selectedId) return;
    const controller = new AbortController();
    read(productsUrl + "/" + encodeURIComponent(selectedId), controller.signal)
      .then(p => {
        if (p.id !== selectedId) throw new Error("產品識別不符。");
        if (!controller.signal.aborted) setCurrent(p);
      })
      .catch(e => { if (!controller.signal.aborted) setSelectionError(e.message); });
    return () => controller.abort();
  }, [selectedId, attempt]);

  useEffect(() => {
    document.title = (selectedId ? (selected ? selected.name + " · " : "") + label : "工作首頁") + " · Workflow Board";
  }, [selectedId, selected, label]);

  useEffect(() => {
    function shortcut(e) {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k" && !document.querySelector("dialog[open]")) {
        e.preventDefault();
        if (!pendingOp && !pending) setModal("search");
      }
    }
    window.addEventListener("keydown", shortcut);
    return () => window.removeEventListener("keydown", shortcut);
  }, [pendingOp, pending]);

  useEffect(() => {
    if (!pending) return;
    function leave(e) { e.preventDefault(); e.returnValue = ""; }
    window.addEventListener("beforeunload", leave);
    return () => window.removeEventListener("beforeunload", leave);
  }, [pending]);

  async function send(command, recover = false) {
    setPending(command);
    setSubmitting(true);
    setOperationError("");
    try {
      const receipt = await submit(command, recover);
      setPending(null);
      if (receipt.accepted) {
        if (command.rename) {
          setCurrent(receipt.product);
          setModal("");
        } else {
          setCreated(receipt.product);
          setModal("created");
        }
      } else {
        setOperationError(messages[receipt.error] || receipt.error);
      }
      if (selectedId) setAttempt(n => n + 1);
      else directory.retry();
    } catch (e) {
      setOperationError(e.message);
    } finally {
      setSubmitting(false);
    }
  }

  function save(event) {
    event.preventDefault();
    if (!canPlan || !name.trim() || pending || (renaming && !product)) return;
    send({
      id: renaming ? product.id : crypto.randomUUID(),
      rename: renaming,
      body: {
        name: name.trim(),
        operationId: crypto.randomUUID(),
        expectedRevision: renaming ? product.revision : 0,
      },
    });
  }

  const onCreate = canPlan ? () => open("create") : undefined;
  const sidebar = <Sidebar product={product} board={selectedId ? board : null} canPlan={canPlan} open={open}/>;
  return <div className="layout">
    <aside className="rail">{sidebar}</aside>
    <main className="workspace">
      <header className="topbar">
        <button className="mobile-trigger icon-button" aria-label="開啟導覽" onClick={() => open("menu")}><Icon name="menu"/></button>
        {selected ? <>
          <h2 className="clip" title={selected.name}>{selected.name}</h2><Icon name="right" size={14}/>
          <a href={boardLink(selected.id, board)}>{label}</a>
        </> : <span>{selectedId ? "產品" : "工作首頁"}</span>}
        <button className="icon-button top-search" aria-label="搜尋工作流與需求" onClick={() => open("search")}><Icon name="search"/></button>
      </header>
      <div className="workspace-body">
        {!canPlan && <p className="readonly-note">唯讀模式 · 可查閱內容，無法編輯。</p>}
        {selected ? children(selected) : selectedId ? (
          selectionError ? <p role="alert">{selectionError} <button onClick={() => setAttempt(n=>n+1)}>重新讀取</button></p>
            : <p>載入產品中…</p>
        ) : <ProductOverview directory={directory} onCreate={onCreate}/>}
      </div>
    </main>
    {modal === "menu" && <Dialog title="導覽" onDismiss={dismiss}><div className="rail mobile-rail">{sidebar}</div></Dialog>}
    {(modal === "search" || modal === "switch") && <ProductSearch switching={modal === "switch"}
      board={selectedId ? board : "scrum"} onCreate={onCreate} onDismiss={dismiss}/>}
    {(modal === "create" || renaming) && <Dialog locked={!!pending}
        title={renaming ? "變更產品名稱" : "建立私人產品"} onDismiss={dismiss}>
      {renaming && <p>目前名稱 · {product?.name}</p>}
      <form onSubmit={save}>
        <fieldset disabled={!!pending}>
          <label>{renaming ? "新產品名稱" : "產品名稱"}
            <input required maxLength={160} value={name} onChange={e => setName(e.target.value)}/>
          </label>
          <div className="board-actions">
            <button type="button" onClick={dismiss}>取消</button>
            <button className="primary" disabled={!name.trim() || (renaming && !product)}>{renaming ? "重新命名" : "建立產品"}</button>
          </div>
        </fieldset>
      </form>
      {operationError && <p role="alert">{operationError}</p>}
      {pending && !submitting && <button onClick={() => send(pending, true)}>確認並重送相同請求</button>}
    </Dialog>}
    {modal === "created" && <Dialog title="從哪裡開始？" onDismiss={dismiss}>
      <p>已建立「{created.name}」。之後可隨時切換看板。</p>
      <div className="search-results">
        <a href={boardLink(created.id,"scrum")}><Icon name="tree"/><span><strong>規劃需求</strong><small>建立第一項產品成果或回報問題</small></span><Icon name="right"/></a>
        <a href={boardLink(created.id,"workflows",{create:1})}><Icon name="board"/><span><strong>直接建立工作流</strong><small>先填寫目標，稍後再連結需求</small></span><Icon name="right"/></a>
      </div>
    </Dialog>}
  </div>;
}
