import React, { useEffect, useMemo, useRef, useState } from "react";
import { childKind, ItemForm, kinds, SprintPicker, TransitionForm } from "./backlog/ItemForm.jsx";
import { BacklogTree, Kind, Relatives, hierarchyFor } from "./backlog/Hierarchy.jsx";
import { withItemLabels } from "./backlog/itemLabels.js";
import { Dialog, Icon, useRecent } from "./ui.jsx";
import { extractNativeId, fetchProductPlanning, isExternalPbi, permitBoardNavigation } from "./workflows/api.js";
import { Flows } from "./backlog/Planning.jsx";
import { EditPeriodDialog, Sprints } from "./backlog/Sprints.jsx";
import { StatusBoard } from "./backlog/StatusBoard.jsx";
import "./backlog/backlog.css";
import { PbiWorkflows } from "./workflows/WorkflowBoard.jsx";
import { DeliveryLink, DeliveryMilestones } from "./delivery/ProductDelivery.jsx";
import { ProductCatalog } from "./external-sources/observation/ProductCatalog.jsx";

const tabs = {
  tree: "待辦階層",
  stages: "狀態看板",
  external: "外部觀察",
};

const settings = { sprints: "Sprint 排程", flows: "狀態流程設定" };

function readView() {
  const params = new URLSearchParams(location.search);
  const view = params.get("layout");
  const kind = params.get("kind");
  return {
    view: Object.hasOwn(tabs, view) || Object.hasOwn(settings, view) ? view : "tree",
    kind: kinds.includes(kind) ? kind : "Epic",
    id: params.get("item"),
    target: "",
  };
}

function countLinks(planning) {
  if (!planning) return null;
  const counts = new Map();
  for (const work of planning.workflows) {
    const ids = new Set(work.pbis.filter(pbi => !isExternalPbi(pbi)).map(extractNativeId));
    for (const id of ids) counts.set(id, (counts.get(id) || 0) + 1);
  }
  return counts;
}

function ItemDetails({ hierarchy, product, item, board, open, run, canPlan, close, target,
  createChild, schedule, onPlanningLoaded }) {
  const heading = useRef(null);
  useEffect(() => {
    heading.current?.focus({ preventScroll: true });
    heading.current?.scrollIntoView({ block: "nearest" });
  }, [item.id]);
  const flow = board.flows[item.kind];
  const siblings = board.items.filter(
    (i) => i.parentId === item.parentId && i.id !== item.id,
  );
  const related = board.items.find((i) => i.id === item.relatedStoryId);
  const sprint = board.sprints.find((s) => s.id === item.sprintId);
  return (
    <section className="item-detail" aria-label="待辦詳情">
      <div className="backlog-heading">
        <span className="detail-id">{item.kind}{item.createdLabel && " · " + item.createdLabel}</span>
        <button className="item-link" onClick={close} aria-label="關閉詳情">
          <Icon name="close" size={15}/>收起
        </button>
      </div>
      <h2 ref={heading} tabIndex={-1}>{item.title}</h2>
      <div className="backlog-attributes">
        <span className="pick-state">{flow.states.find((s) => s.id === item.stateId)?.label}</span>
        {canPlan && board.sprints.length > 0
          ? <button onClick={() => schedule(item)}>
              <Icon name="calendar" size={16}/>Sprint · {sprint?.name || "未排期"}<Icon name="down" size={14}/>
            </button>
          : <span>Sprint · {sprint?.name || "未排期"}</span>}
      </div>
      <Relatives item={item} model={hierarchy} open={open} createChild={createChild}/>
      <p className="backlog-description">{item.description || "尚無說明"}</p>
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
                  {related.displayName}
                </button>
              </dd>
            </>
          )}
        </dl>
      )}
      <PbiWorkflows key={item.sourceVersion} product={product} item={item}
        canPlan={canPlan} onPlanningLoaded={onPlanningLoaded}/>
      <div className="backlog-delivery"><DeliveryLink itemId={item.id}/><Icon name="go" size={16}/></div>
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
                        {i.displayName}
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

function EmptyBacklog({ canPlan, create }) {
  if (!canPlan) return <div className="backlog-empty"><h2>還沒有需求</h2><p>目前為唯讀模式。</p></div>;
  return <section className="backlog-start" aria-label="建立第一張需求">
    <h2>想先記下什麼？</h2>
    <p>選擇一種需求開始，之後可以再分解、排期或關聯工作流。</p>
    <div>
      {[
        ["Epic", "規劃產品成果", "例如，開放線上預約"],
        ["User Story", "描述使用者需求", "例如，讓顧客查詢可預約的時段"],
        ["Bug", "回報問題", "記錄預期行為與實際發生的情況"],
      ].map(([kind, goal, example]) => (
        <button key={kind} aria-label={"新增 " + kind} onClick={() => create(kind)}>
          <span><Kind kind={kind}/>{kind}<Icon name="plus" size={17}/></span>
          <strong>{goal}</strong>
          <small>{example}</small>
        </button>
      ))}
    </div>
  </section>;
}

function EditDialog({ editor, board, onCancel, run, blocked, feedback }) {
  if (editor.period) return <EditPeriodDialog sprintId={editor.period} board={board} onCancel={onCancel}
    run={run} blocked={blocked} feedback={feedback}/>;
  const { schedule, parent } = editor;
  const assignment = schedule && board.items.find(i => i.id === schedule.id);
  const heading = schedule ? "調整排期" : parent ? "新增 " + childKind(parent.kind) : "新增需求";

  function assign(event) {
    event.preventDefault();
    const { id: itemId, title, description, relatedStoryId, expectedBehavior, actualBehavior } = assignment;
    const sprintId = new FormData(event.currentTarget).get("sprint") || null;
    run("edit", { itemId, title, description, relatedStoryId, expectedBehavior, actualBehavior, sprintId });
  }

  return <Dialog title={heading} onDismiss={onCancel} locked={blocked}>
    {feedback}
    <fieldset disabled={blocked}>
      {assignment ? (
        <form onSubmit={assign}>
          <strong>{assignment.displayName}</strong>
          <SprintPicker board={board} value={assignment.sprintId}/>
          <p>只調整這張卡的排期。父子項目與工作階段維持原狀。</p>
          <button className="primary">確認排期</button>
        </form>
      ) : (
        <>
          <ItemForm board={board} run={run} parent={parent} initialKind={editor.kind}/>
        </>
      )}
    </fieldset>
  </Dialog>;
}

export function ProductBacklog({ product, canPlan }) {
  const url = "/api/local/products/" + product.id + "/backlog";
  const [board, setBoard] = useState(null),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  const [editor, setEditor] = useState(null);
  const [createdSprint, setCreatedSprint] = useState(null);
  const [lastCreation, setLastCreation] = useState(null);
  const awaitingSprint = createdSprint && (!board || board.calendarRevision < createdSprint.revision);
  const [planning, setPlanning] = useState(null);
  const [linksError, setLinksError] = useState(false);
  const [{ view, kind, id, target }, setView] = useState(readView);
  const hierarchy = useMemo(() => board && hierarchyFor(board), [board]);
  const counts = useMemo(() => countLinks(planning), [planning]);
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
      if (n === loadId.current) setBoard({ ...b, items: withItemLabels(b.items) });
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
  useEffect(() => {
    function restore() {
      setView(readView());
      setEditor(null);
      if (!awaitingSprint) setCreatedSprint(null);
    }
    window.addEventListener("popstate", restore);
    return () => window.removeEventListener("popstate", restore);
  }, [awaitingSprint]);

  // Selected cards refresh the same counts when a work is linked or created.
  useEffect(() => {
    if (id || view !== "tree" || planning) return;
    const controller = new AbortController();
    fetchProductPlanning(product.id, controller.signal).then(data => {
      if (!controller.signal.aborted) setPlanning(data);
    }).catch(() => {
      if (!controller.signal.aborted) setLinksError(true);
    });
    return () => controller.abort();
  }, [product.id, id, view, planning]);

  function changeView(tab, item = null, workKind = kind, to = "") {
    if (!permitBoardNavigation()) return;
    const u = new URL(location.href);
    for (const [k, v] of Object.entries({
      layout: tab === "tree" ? null : tab,
      item,
      kind: tab === "stages" ? workKind : null,
    }))
      if (v) u.searchParams.set(k, v);
      else u.searchParams.delete(k);
    if (u.href !== location.href) {
      history.pushState(null, "", u);
      window.dispatchEvent(new PopStateEvent("popstate"));
    }
    setView({ view: tab, id: item, kind: workKind, target: to });
  }
  function open(item, to = "") {
    if (item) changeView(view, item.id, item.kind, to);
  }
  function close() {
    changeView(view);
    requestAnimationFrame(() => {
      const row = document.querySelector('[data-card-id="' + CSS.escape(id) + '"]');
      row?.focus();
    });
  }
  function edit(options) {
    setError("");
    setEditor(options);
  }
  const schedule = item => edit({ schedule: item });
  function remember(cmd) {
    setPending(cmd);
    if (cmd) sessionStorage.setItem(key, JSON.stringify(cmd));
    else sessionStorage.removeItem(key);
  }
  async function execute(cmd, recover = false) {
    if (lock.current || !canPlan) return false;
    const address = location.href;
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
        if (!receipt.accepted) {
          const reason = receipt.error || "操作遭拒絕。";
          setError(receipt.status === 409 ? reason + " 請核對最新內容後再送出。" : reason);
        }
        await load();
        if (receipt.accepted) {
          setEditor(null);
          // A recovered receipt completes the same form as the original response.
          if (["createSprint", "rescheduleSprint"].includes(cmd.body.type) && address === location.href) {
            if (cmd.body.type === "createSprint") setLastCreation(receipt.revision);
            setCreatedSprint({ ...cmd.body.data, revision: receipt.revision, changed: cmd.body.type === "rescheduleSprint" });
          }
          if (["create", "createStoryWithParents"].includes(cmd.body.type) && address === location.href) {
            changeView(view === "stages" ? view : "tree", cmd.body.data.itemId, cmd.body.data.kind ?? "User Story");
          }
        }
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
  function run(type, data) {
    if (pending) return Promise.resolve(false);
    const expectedRevision = ["createSprint", "rescheduleSprint", "configureSprints"].includes(type)
      ? board.calendarRevision
      : board.revision;
    return execute({
      operationId: crypto.randomUUID(),
      body: { expectedRevision, type, data },
    });
  }
  const selected = board?.items.find((i) => i.id === id);
  useRecent("item", selected?.id, selected?.displayName);
  const blocked = busy || Boolean(pending && canPlan);
  const feedback = <>
    {error && <p role="alert">{error}</p>}
    {pending && canPlan && (
      <button disabled={busy} onClick={() => execute(pending, true)}>
        確認並重送原請求
      </button>
    )}
  </>;
  if (awaitingSprint)
    return <>
      <p role="status">{createdSprint.changed ? "已調整週期" : "已建立「" + createdSprint.name + "」"}，尚未讀回最新排程。請重新讀取，不必再次送出。</p>
      {feedback}
      <button disabled={busy} onClick={() => { setError(""); load(); }}>重新讀取待辦</button>
    </>;
  if (!board) return <>{feedback}<button onClick={load}>重新讀取待辦</button></>;

  const configuring = Object.hasOwn(settings, view);
  const createChild = canPlan ? parent => edit({ parent }) : null;
  const detail = selected ? (
    <ItemDetails
      key={selected.id}
      product={product}
      item={selected}
      board={board}
      open={open}
      run={run}
      canPlan={canPlan}
      close={close}
      target={target}
      hierarchy={hierarchy}
      createChild={createChild}
      schedule={schedule}
      onPlanningLoaded={setPlanning}
    />
  ) : id ? (
    <div className="backlog-empty">
      <p>此產品查無該需求。</p><button onClick={close}>返回清單</button>
    </div>
  ) : null;

  return (
    <div className="backlog">
      {!editor && feedback}
      <fieldset disabled={blocked} className="board-panel">
        <div className="backlog-heading">
          <h1>需求看板</h1>
          {canPlan && view === "tree" && (
            <button className="primary" onClick={() => edit({})}>
              <Icon name="plus" size={16}/>新增需求
            </button>
          )}
        </div>
        <nav className="backlog-tabs" aria-label="看板檢視">
          {Object.entries(tabs).map(([tab, label]) => (
            <button key={tab} aria-pressed={view === tab} onClick={() => changeView(tab)}>
              {label}{tab === "tree" && <span aria-hidden="true">{board.items.length}</span>}
            </button>
          ))}
          <button className="backlog-config" aria-pressed={configuring} onClick={() => !configuring && changeView("sprints")}>
            <Icon name="settings" size={16}/>設定
          </button>
        </nav>
        {configuring && <nav className="planning-settings" aria-label="需求看板設定">
          {Object.entries(settings).map(([tab, label]) => (
            <button key={tab} aria-pressed={view === tab} onClick={() => changeView(tab)}>
              <Icon name={tab === "sprints" ? "calendar" : "branch"} size={16}/>{label}
            </button>
          ))}
        </nav>}
        {view === "external" ? (
          <ProductCatalog product={product} canPlan={canPlan} embedded/>
        ) : view === "flows" ? (
          <Flows board={board} run={run} canPlan={canPlan}/>
        ) : (
          <div className={detail ? "backlog-split" : "backlog-list"}>
            <div className="backlog-content">
              {view === "stages" ? (
                <>
                  <StatusBoard board={board} selectedId={id} create={k => edit({kind:k})} blocked={blocked} run={run} kind={kind} choose={k => changeView("stages", null, k)}
                    open={open} canPlan={canPlan}/>
                  <DeliveryMilestones productId={product.id} board={board} kind={kind} canPlan={canPlan && !blocked}/>
                </>
              ) : view === "sprints" ? (
                <Sprints key={lastCreation} created={createdSprint} adjust={period => edit({period})}
                  board={board} run={run} canPlan={canPlan} open={open} schedule={schedule}/>
              ) : board.items.length > 0 ? (
                <>
                  {!counts && linksError && <p role="alert">目前無法讀取關聯工作流數，請打開需求重試。</p>}
                  <BacklogTree model={hierarchy} selectedId={id} open={open} counts={counts} run={run}
                    createChild={createChild} blocked={blocked} revision={board.revision}/>
                </>
              ) : (
                <EmptyBacklog canPlan={canPlan} create={kind => edit({ kind })}/>
              )}
            </div>
            {detail}
          </div>
        )}
      </fieldset>
      {editor && canPlan && <EditDialog editor={editor} board={board}
        onCancel={() => { setEditor(null); setError(""); }}
        run={run} blocked={blocked} feedback={feedback}/>}
    </div>
  );
}
