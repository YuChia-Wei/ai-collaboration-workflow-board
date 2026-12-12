import React, { useEffect, useRef, useState } from "react";
import { ItemForm, kinds, TransitionForm } from "./backlog/ItemForm.jsx";
import { Flows, Sprints } from "./backlog/Planning.jsx";
import "./backlog/backlog.css";
import { PbiWorkflows } from "./workflows/WorkflowBoard.jsx";
import { DeliveryLink, DeliveryMilestones } from "./delivery/ProductDelivery.jsx";
import { ProductCatalog } from "./catalog/ProductCatalog.jsx";

const tabs = {
  tree: "待辦階層",
  stages: "狀態看板",
  sprints: "Sprint",
  flows: "工作流程設定",
};
const params = () => new URLSearchParams(location.search);

function Tree({ byParent, parent = null, open, stateLabel }) {
  const items = byParent.get(parent);
  if (!items?.length) return null;
  return (
    <ul className="tree">
      {items.map((item) => (
        <li key={item.id}>
          <div className="row">
            <span className="kind" data-kind={item.kind}>
              {item.kind}
            </span>
            <button className="item-link" onClick={() => open(item)}>
              {item.title}
            </button>
            <small>{stateLabel(item)}</small>
          </div>
          <Tree
            byParent={byParent}
            parent={item.id}
            open={open}
            stateLabel={stateLabel}
          />
        </li>
      ))}
    </ul>
  );
}

function ItemDetails({ product, item, board, open, run, canPlan, close, target }) {
  const flow = board.flows[item.kind];
  const siblings = board.items.filter(
    (i) => i.parentId === item.parentId && i.id !== item.id,
  );
  const related = board.items.find((i) => i.id === item.relatedStoryId);
  const parent = board.items.find((i) => i.id === item.parentId);
  const children = board.items.filter((i) => i.parentId === item.id);
  const sprint = board.sprints.find((s) => s.id === item.sprintId);
  return (
    <section className="item-detail" aria-label="待辦詳情">
      <div className="section-title">
        <span>
          {item.kind} ・ {flow.states.find((s) => s.id === item.stateId)?.label}
        </span>
        <button className="subtle" onClick={close}>
          關閉詳情
        </button>
      </div>
      <h2>{item.title}</h2>
      {(parent || children.length > 0) && (
        <nav className="row" aria-label="待辦階層">
          {parent && <button className="item-link" onClick={() => open(parent)}>上層 · {parent.title}</button>}
          {children.map(child => (
            <button key={child.id} className="item-link" onClick={() => open(child)}>下層 · {child.title}</button>
          ))}
        </nav>
      )}
      <DeliveryLink itemId={item.id}/>
      <PbiWorkflows product={product} item={item} canPlan={canPlan}/>
      <p>{item.description || "尚無說明"}</p>
      <p>Sprint · {sprint?.name || "未排期"}</p>
      {item.kind === "Bug" && (
        <dl>
          <dt>預期行為</dt>
          <dd>{item.expectedBehavior}</dd>
          <dt>實際行為</dt>
          <dd>{item.actualBehavior}</dd>
          {related && (
            <>
              <dt>相關 User Story</dt>
              <dd>
                <button className="item-link" onClick={() => open(related)}>
                  {related.title}
                </button>
              </dd>
            </>
          )}
        </dl>
      )}
      {canPlan && (
        <>
          <details>
            <summary>編輯待辦</summary>
            <ItemForm
              key={item.sourceVersion}
              item={item}
              board={board}
              run={run}
            />
          </details>
          {siblings.length > 0 && (
            <details>
              <summary>調整同層順序</summary>
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  run("move", {
                    itemId: item.id,
                    beforeId:
                      new FormData(e.currentTarget).get("before") || null,
                  });
                }}
              >
                <label>
                  移到哪一項之前
                  <select name="before">
                    <option value="">同層末端</option>
                    {siblings.map((i) => (
                      <option key={i.id} value={i.id}>
                        {i.title}
                      </option>
                    ))}
                  </select>
                </label>
                <button>儲存順序</button>
              </form>
            </details>
          )}
          <h3>轉換階段</h3>
          <TransitionForm
            key={item.sourceVersion + ":" + target}
            board={board}
            item={item}
            run={run}
            target={target}
          />
        </>
      )}
      <h3>階段紀錄</h3>
      <ol className="history">
        {item.history.map((h) => (
          <li key={h.revision}>
            <strong>
              {h.from ? h.from.label + " → " : ""}
              {h.to.label}
            </strong>{" "}
            · {h.actor} ·{" "}
            <time dateTime={h.at}>
              {new Date(h.at).toLocaleString("zh-TW")}
            </time>
            {h.reason && <div>{h.reason}</div>}
            {h.resolution && (
              <div>
                {h.resolution === "duplicate" ? "重複" : "不修正"}{" "}
                {h.originalId && (
                  <button
                    className="item-link"
                    onClick={() =>
                      open(board.items.find((i) => i.id === h.originalId))
                    }
                  >
                    查看原始 Bug
                  </button>
                )}
              </div>
            )}
          </li>
        ))}
      </ol>
    </section>
  );
}

function Stages({ board, kind, choose, open, canPlan }) {
  const flow = board.flows[kind];
  return (
    <>
      <label className="filter">
        工作類型
        <select value={kind} onChange={(e) => choose(e.target.value)}>
          {kinds.map((k) => (
            <option key={k}>{k}</option>
          ))}
        </select>
      </label>
      <div className="lanes">
        {flow.states.map((state) => (
          <section
            key={state.id}
            onDragOver={(e) => canPlan && e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault();
              const item = board.items.find(
                (i) => i.id === e.dataTransfer.getData("text/plain"),
              );
              if (
                canPlan &&
                item?.kind === kind &&
                flow.transitions.some(
                  (t) => t.from === item.stateId && t.to === state.id,
                )
              )
                open(item, state.id);
            }}
          >
            <h2>{state.label}</h2>
            {board.items
              .filter((i) => i.kind === kind && i.stateId === state.id)
              .map((i) => (
                <button
                  className="work-card"
                  key={i.id}
                  draggable={canPlan}
                  onDragStart={(e) =>
                    e.dataTransfer.setData("text/plain", i.id)
                  }
                  onClick={() => open(i)}
                >
                  {i.title}
                </button>
              ))}
          </section>
        ))}
      </div>
    </>
  );
}

export function ProductBacklog({ product, canPlan }) {
  const url = "/api/local/products/" + product.id + "/backlog";
  const [board, setBoard] = useState(null),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  const [view, setView] = useState(() => params().get("layout") || "tree");
  const [kind, setKind] = useState(() =>
    kinds.includes(params().get("kind")) ? params().get("kind") : "Epic",
  );
  const [id, setId] = useState(() => params().get("item")),
    [target, setTarget] = useState("");
  const key = "workflow-board/backlog/" + product.id;
  const [pending, setPending] = useState(() => {
    try {
      return JSON.parse(sessionStorage.getItem(key));
    } catch {
      return null;
    }
  });
  const lock = useRef(false),
    loadId = useRef(0);
  async function load() {
    const n = ++loadId.current;
    try {
      const r = await fetch(url);
      if (!r.ok) throw new Error("無法讀取產品待辦。");
      const b = await r.json();
      if (n === loadId.current) setBoard(b);
    } catch (e) {
      if (n === loadId.current) setError(e.message);
    }
  }
  useEffect(() => {
    load();
    return () => {
      loadId.current++;
    };
  }, [url]);
  function changeView(tab, item = null, workKind = kind, to = "") {
    const u = new URL(location.href);
    for (const [k, v] of Object.entries({
      layout: tab === "tree" ? null : tab,
      item,
      kind: tab === "stages" ? workKind : null,
    }))
      if (v) u.searchParams.set(k, v);
      else u.searchParams.delete(k);
    history.replaceState(null, "", u);
    setView(tab);
    setId(item);
    setKind(workKind);
    setTarget(to);
  }
  function open(item, to = "") {
    if (item) changeView(view, item.id, kind, to);
  }
  function remember(cmd) {
    setPending(cmd);
    if (cmd) sessionStorage.setItem(key, JSON.stringify(cmd));
    else sessionStorage.removeItem(key);
  }
  async function execute(cmd, recover = false) {
    if (lock.current || !canPlan) return false;
    lock.current = true;
    setBusy(true);
    setError("");
    try {
      remember(cmd);
      const endpoint = url + "/operations/" + cmd.operationId;
      let r = recover ? await fetch(endpoint) : null;
      const sending = !r || r.status === 404;
      if (sending)
        r = await fetch(endpoint, {
          method: "PUT",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(cmd.body),
        });
      const receipt = await r.json();
      if (
        receipt.productId === product.id &&
        receipt.operationId === cmd.operationId &&
        typeof receipt.accepted === "boolean" &&
        Number.isInteger(receipt.revision) &&
        (sending ? r.status === receipt.status : r.status === 200) &&
        (receipt.accepted
          ? receipt.status === 200 &&
            receipt.revision === cmd.body.expectedRevision + 1
          : [400, 404, 409].includes(receipt.status) &&
            typeof receipt.error === "string")
      ) {
        remember(null);
        if (!receipt.accepted) setError(receipt.error || "操作遭拒絕。");
        await load();
        return receipt.accepted;
      }
      if (
        sending &&
        !r.ok &&
        [400, 403, 404, 409].includes(r.status) &&
        typeof receipt.error === "string" &&
        !(
          "operationId" in receipt ||
          "productId" in receipt ||
          "accepted" in receipt
        )
      ) {
        remember(null);
        setError(receipt.error);
        await load();
        return false;
      }
      throw new Error("尚未確認操作結果。");
    } catch (e) {
      setError("尚未確認操作結果，請查詢並重送原請求。");
      return false;
    } finally {
      lock.current = false;
      setBusy(false);
    }
  }
  const run = (type, data) =>
    pending
      ? Promise.resolve(false)
      : execute({
          operationId: crypto.randomUUID(),
          body: { expectedRevision: board.revision, type, data },
        });
  const selected = board?.items.find((i) => i.id === id);
  const byParent = new Map();
  for (const i of board?.items || []) {
    if (!byParent.has(i.parentId)) byParent.set(i.parentId, []);
    byParent.get(i.parentId).push(i);
  }
  return (
    <>
      <header>
        <p>Scrum Board</p>
        <h1>{product.name}</h1>
      </header>
      {error && <p role="alert">{error}</p>}
      {pending && canPlan && (
        <button disabled={busy} onClick={() => execute(pending, true)}>
          確認並重送原請求
        </button>
      )}
      {board ? (
        <fieldset
          disabled={busy || Boolean(pending && canPlan)}
          className="board-panel"
        >
          <div className="tabs" aria-label="看板檢視">
            {Object.entries(tabs).map(([tab, label]) => (
              <button
                key={tab}
                aria-pressed={view === tab}
                onClick={() => changeView(tab)}
              >
                {label}
              </button>
            ))}
          </div>
          {view === "stages" ? (
            <><Stages
              board={board}
              kind={kind}
              choose={(k) => changeView("stages", null, k)}
              open={open}
              canPlan={canPlan}
            />
            <DeliveryMilestones productId={product.id} board={board} kind={kind} canPlan={canPlan}/></>
          ) : view === "sprints" ? (
            <Sprints board={board} run={run} canPlan={canPlan} />
          ) : view === "flows" ? (
            <Flows board={board} run={run} canPlan={canPlan} />
          ) : (
            <section>
              <div className="section-title">
                <h2>產品待辦</h2>
                <span>{board.items.length} 項</span>
              </div>
              {board.items.length ? (
                <Tree
                  byParent={byParent}
                  open={open}
                  stateLabel={(i) =>
                    board.flows[i.kind].states.find((s) => s.id === i.stateId)
                      ?.label
                  }
                />
              ) : (
                <p className="empty">目前沒有待辦項目。</p>
              )}
            </section>
          )}
          {selected && (
            <ItemDetails
              key={selected.id}
              product={product}
              item={selected}
              board={board}
              open={open}
              run={run}
              canPlan={canPlan}
              close={() => changeView(view)}
              target={target}
            />
          )}
          {canPlan && view === "tree" && (
            <section>
              <h2>新增待辦</h2>
              <ItemForm board={board} run={run} />
            </section>
          )}
          {view === "tree" && <ProductCatalog product={product} canPlan={canPlan} embedded/>}
        </fieldset>
      ) : (
        <button onClick={load}>重新讀取待辦</button>
      )}
    </>
  );
}
