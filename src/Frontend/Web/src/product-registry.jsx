import React, { useEffect, useState } from "react";
import { ProductOverview } from "./workflows/WorkflowBoard.jsx";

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

export function ProductDirectory({ selectedId, onSelect, canPlan, children }) {
  const [items, setItems] = useState([]);
  const [next, setNext] = useState(null);
  const [pageCursor, setPageCursor] = useState(null);
  const [loadVersion, setLoadVersion] = useState(0);
  const [current, setCurrent] = useState(null);
  const [loading, setLoading] = useState(true);
  const [listError, setListError] = useState("");
  const [selectionError, setSelectionError] = useState("");
  const [operationError, setOperationError] = useState("");
  const [pending, setPending] = useState(null);
  const [submitting, setSubmitting] = useState(false);
  const [newName, setNewName] = useState("");

  function refresh() {
    setPageCursor(null);
    setLoadVersion((n) => n + 1);
  }

  useEffect(() => {
    const controller = new AbortController();
    setLoading(true);
    setListError("");
    const query = pageCursor ? "?cursor=" + pageCursor : "";
    read(productsUrl + query, controller.signal)
      .then((page) => {
        if (controller.signal.aborted) return;
        setItems((existing) =>
          pageCursor ? [...existing, ...page.items] : page.items,
        );
        setNext(page.nextCursor);
      })
      .catch((e) => {
        if (!controller.signal.aborted) setListError(e.message);
      })
      .finally(() => {
        if (!controller.signal.aborted) setLoading(false);
      });
    return () => controller.abort();
  }, [loadVersion, pageCursor]);

  useEffect(() => {
    setCurrent(null);
    setSelectionError("");
    if (!selectedId) return;
    const controller = new AbortController();
    read(productsUrl + "/" + encodeURIComponent(selectedId), controller.signal)
      .then((product) => {
        if (!controller.signal.aborted) setCurrent(product);
      })
      .catch((e) => {
        if (!controller.signal.aborted) setSelectionError(e.message);
      });
    return () => controller.abort();
  }, [selectedId, loadVersion]);

  async function send(command, recover = false) {
    setPending(command);
    setSubmitting(true);
    setOperationError("");
    try {
      const receipt = await submit(command, recover);
      setPending(null);
      if (receipt.accepted) {
        if (!command.rename) setNewName("");
        onSelect(command.id);
      } else {
        setOperationError(messages[receipt.error] || receipt.error);
      }
      refresh();
    } catch (e) {
      setOperationError(e.message);
    } finally {
      setSubmitting(false);
    }
  }

  function create(event) {
    event.preventDefault();
    send({
      id: crypto.randomUUID(),
      rename: false,
      body: {
        name: newName.trim(),
        operationId: crypto.randomUUID(),
        expectedRevision: 0,
      },
    });
  }

  function rename(event) {
    event.preventDefault();
    const name = String(new FormData(event.currentTarget).get("name")).trim();
    if (!name) return;
    send({
      id: current.id,
      rename: true,
      body: {
        name,
        operationId: crypto.randomUUID(),
        expectedRevision: current.revision,
      },
    });
  }

  const selected = current?.id === selectedId ? current : null;
  return (
    <div className="layout">
      <aside>
        <div className="brand">
          <span aria-hidden="true">▦</span> Workflow Board
        </div>
        <h2>我的產品</h2>
        <nav aria-label="產品">
          <a href="/" aria-current={!selectedId ? "page" : undefined}>所有產品</a>
          {items.map((product) => (
            <a
              key={product.id}
              href={"?board=scrum#" + product.id}
              aria-current={product.id === selectedId ? "page" : undefined}
            >
              {product.name}
            </a>
          ))}
        </nav>
        {next && (
          <button disabled={loading} onClick={() => setPageCursor(next)}>
            更多產品
          </button>
        )}
        {loading && <p>載入產品中…</p>}
        {listError && (
          <p role="alert">
            {listError} <button onClick={refresh}>重新讀取</button>
          </p>
        )}
        {canPlan && (
          <form onSubmit={create}>
            <fieldset disabled={!!pending || submitting}>
              <label>
                產品名稱
                <input
                  required
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                />
              </label>
              <button disabled={!newName.trim()}>建立產品</button>
            </fieldset>
          </form>
        )}
        {selected && canPlan && (
          <form key={selected.id + ":" + selected.revision} onSubmit={rename}>
            <fieldset disabled={!!pending || submitting}>
              <label>
                新產品名稱
                <input name="name" required defaultValue={selected.name} />
              </label>
              <button>重新命名</button>
            </fieldset>
          </form>
        )}
        {operationError && <p role="alert">{operationError}</p>}
        {pending && !submitting && (
          <button onClick={() => send(pending, true)}>
            確認並重送相同請求
          </button>
        )}
      </aside>
      <main>
        {selected ? (
          children(selected)
        ) : selectedId ? (
          selectionError ? (
            <p role="alert">
              {selectionError} <button onClick={refresh}>重新讀取</button>
            </p>
          ) : (
            <p>載入產品中…</p>
          )
        ) : (
          <ProductOverview products={items} onSelect={onSelect}/>
        )}
      </main>
    </div>
  );
}
