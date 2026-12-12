import React, { useLayoutEffect, useRef, useState } from "react";
import { Dialog, Icon } from "../ui.jsx";
import { kinds, TransitionForm } from "./ItemForm.jsx";
import "./status-board.css";

// The delivery lanes can also receive a card. Never paste its ID into a text field.
export const statusCardType = "application/x-workflow-board-item";

function StatusCard({ item, selected, parent, sprint, open, move, dragging, start, end, focusRef }) {
  return <article className="stage-card" data-dragging={dragging || undefined}>
    <button className="stage-open" data-card-id={item.id} aria-label={item.displayName}
      aria-current={selected ? "true" : undefined} onClick={() => open(item)} ref={focusRef}
      draggable={Boolean(move)} onDragStart={start} onDragEnd={end}>
      <span className="stage-caption">
        <span className="kind" data-kind={item.kind}>{item.kind === "User Story" ? "US" : item.kind[0]}</span>
        <span className="clip" title={parent?.displayName}>{parent?.displayName ?? item.kind}</span>
        <Icon name={move ? "grip" : "right"} size={16}/>
      </span>
      <strong>{item.title}</strong>
      {item.createdLabel && <small className="same-title">{item.createdLabel}</small>}
      {item.description && <span className="stage-summary">{item.description}</span>}
      <span className="stage-sprint" title={sprint}><Icon name="calendar" size={14}/>
        <span className="clip">{sprint ?? "未排期"}</span>
      </span>
    </button>
    {move && <button className="stage-move" aria-label={"移動 · " + item.displayName} aria-haspopup="dialog"
      onClick={move}>移動<Icon name="go" size={14}/></button>}
  </article>;
}

function StageAction({ board, item, target, submit, dismiss, blocked }) {
  const flow = board.flows[item.kind];
  const current = flow.states.find(state => state.id === item.stateId);
  const [warning, setWarning] = useState("");
  async function confirm(type, data) {
    if (data.resolution && !data.reason.trim()) {
      setWarning("請填寫結案原因。");
      return;
    }
    dismiss();
    return submit(item, data);
  }
  return <Dialog title={target ? "Bug 結案處置" : "移動需求"} onDismiss={dismiss} locked={blocked}>
    <div className="stage-action">
      <strong>{item.displayName}</strong>
      <p>{item.kind} · 目前階段為 {current.label}</p>
      {target && <p>直接結案須填寫處置和原因。重複回報還需要選擇原始 Bug。</p>}
      {warning && <p role="alert">{warning}</p>}
      <TransitionForm board={board} item={item} target={target} run={confirm}/>
    </div>
  </Dialog>;
}

export function StatusBoard({ board, kind, choose, open, canPlan, blocked, run, create, selectedId }) {
  const [drag, setDrag] = useState(null);
  const [hover, setHover] = useState(null);
  const [action, setAction] = useState(null);
  const [moved, setMoved] = useState(null);
  const focusRef = useRef(null);
  const flow = board.flows[kind];
  const states = new Map(flow.states.map(state => [state.id, state]));
  const byKind = Map.groupBy(board.items, item => item.kind);
  const grouped = Map.groupBy(byKind.get(kind) ?? [], item => item.stateId);
  const items = new Map(board.items.map(item => [item.id, item]));
  const sprints = new Map(board.sprints.map(s => [s.id, s.name]));
  const editable = canPlan && !blocked;
  const dragging = editable && drag?.revision === board.revision && drag.kind === kind && items.get(drag.id);
  const targets = new Map(flow.transitions.filter(edge => edge.from === dragging?.stateId).map(edge => [edge.to, edge]));
  const invalid = dragging && hover && hover !== dragging.stateId && !targets.has(hover);
  const completed = moved?.revision === board.revision && items.get(moved.id);
  const movedCard = completed?.kind === kind && completed.stateId === moved.to && completed;
  const parentKind = { Feature: "Epic", Task: "User Story" }[kind];
  const missingParent = parentKind && !byKind.has(parentKind);
  const createKind = missingParent ? parentKind : kind;

  useLayoutEffect(() => {
    if (!movedCard) return;
    focusRef.current?.focus({ preventScroll: true });
    focusRef.current?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [movedCard]);

  async function submit(item, data) {
    if (!editable) return;
    setMoved(null);
    if (await run("transition", data)) {
      setMoved({ id: item.id, to: data.toState, revision: board.revision + 1 });
    }
  }

  function start(event, item) {
    if (!editable) return event.preventDefault();
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData(statusCardType, item.id);
    setDrag({ id: item.id, kind, revision: board.revision });
    setMoved(null);
  }

  function end() {
    setDrag(null);
    setHover(null);
  }

  function over(event, state) {
    if (!dragging || !event.dataTransfer.types.includes(statusCardType)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = targets.has(state.id) ? "move" : "none";
    setHover(state.id);
  }

  function drop(event, state) {
    event.preventDefault();
    end();
    const edge = targets.get(state.id);
    if (!edge || !dragging || event.dataTransfer.getData(statusCardType) !== dragging.id) return;
    if (edge.mode === "bug_resolution") setAction({ item: dragging, target: edge.to });
    else if (edge.mode === "normal") submit(dragging, { itemId: dragging.id, toState: edge.to });
  }

  return <>
    <div className="stage-tools">
      <label>工作類型
        <select value={kind} onChange={e => { end(); setMoved(null); choose(e.target.value); }}>
          {kinds.map(k => <option key={k} value={k}>{k}（{byKind.get(k)?.length ?? 0}）</option>)}
        </select>
      </label>
      <span role="status" className="stage-hint">
        {movedCard ? <>已將「{movedCard.displayName}」移至 {states.get(movedCard.stateId).label}</>
          : invalid ? "無法直接移至「" + states.get(hover).label + "」"
          : dragging ? "可拖至 " + [...targets.keys()].map(key => states.get(key).label).join("、")
          : canPlan && grouped.size > 0 && "拖曳卡片或選擇「移動」變更階段"}
      </span>
    </div>
    <div key={kind} className="lanes stage-lanes" role="region" aria-label={kind + " 狀態看板"} tabIndex={0}>
      {flow.states.map(state => {
        const cards = grouped.get(state.id) ?? [];
        const initial = flow.initial === state.id;
        const edge = targets.get(state.id);
        const color = initial ? "initial" : state.category;
        return <section key={state.id} aria-label={state.label} data-category={color}
          data-target={edge ? (hover === state.id ? "over" : "allowed") : undefined}
          onDragOver={event => over(event, state)}
          onDragLeave={event => { if (!event.currentTarget.contains(event.relatedTarget)) setHover(null); }}
          onDrop={event => drop(event, state)}>
          <div className="stage-header">
            <Icon name={initial ? "pending" : color === "closed" ? "done" : "doing"} size={17}/>
            <h2>{state.label}</h2><span>{cards.length}</span>
            {initial && canPlan && cards.length > 0 &&
              <button className="icon-button" aria-label={"新增 " + kind} title={"新增 " + kind}
                onClick={() => create(kind)}><Icon name="plus" size={18}/></button>}
          </div>
          {edge && <p className="stage-drop">
            {edge.mode === "bug_resolution" ? "放開後填寫處置與原因" : "放開以移至此欄"}
          </p>}
          {!cards.length && !edge && <div className="stage-empty">
            {initial && canPlan
              ? <>
                {missingParent && <p>請先建立 {parentKind}，再新增 {kind}。</p>}
                <button onClick={() => create(createKind)}><Icon name="plus" size={16}/>新增 {createKind}</button>
              </>
              : "尚無項目"}
          </div>}
          {cards.map(item => <StatusCard key={item.id} item={item}
            selected={item.id === selectedId} parent={items.get(item.parentId)} sprint={sprints.get(item.sprintId)}
            move={canPlan ? () => setAction({ item }) : null} open={open}
            dragging={dragging?.id === item.id} start={event => start(event, item)} end={end}
            focusRef={item.id === movedCard?.id ? focusRef : null}/>)}
        </section>;
      })}
    </div>
    {action && canPlan && <StageAction {...action} board={board} submit={submit}
      blocked={blocked} dismiss={() => setAction(null)}/>}
  </>;
}
