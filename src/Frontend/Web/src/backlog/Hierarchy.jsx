import React, { useLayoutEffect, useState } from "react";
import { Icon } from "../ui.jsx";
import { childKind, kinds } from "./ItemForm.jsx";
import "./hierarchy.css";

export function Kind({ kind }) {
  return <span className="kind" title={kind} data-kind={kind}>
    {kind === "User Story" ? "US" : kind[0]}
  </span>;
}

export function hierarchyFor(board) {
  const states = new Map(Object.entries(board.flows).map(([kind, flow]) =>
    [kind, new Map(flow.states.map(state => [state.id, state]))]));
  const sprints = new Map(board.sprints.map(s => [s.id, s.name]));
  return {
    byId: new Map(board.items.map(i => [i.id, i])),
    byParent: Map.groupBy(board.items, i => i.parentId ?? null),
    state: item => states.get(item.kind).get(item.stateId),
    sprint: item => sprints.get(item.sprintId) ?? "未排期",
  };
}

function Stage({ state }) {
  return <span className="pick-state" data-category={state.category}>{state.label}</span>;
}

function Relative({ item, model, open, parent = false }) {
  return <button className="relative-card" onClick={() => open(item)}
    aria-label={(parent ? "上層 · " : "下層 · ") + item.displayName}>
    <Kind kind={item.kind}/>
    <span className="relative-info">
      <strong>{item.title}</strong>
      {item.createdLabel && <small className="same-title">{item.createdLabel}</small>}
      <small>{item.kind}<span>·</span><Icon name="calendar" size={13}/>{model.sprint(item)}</small>
    </span>
    <Stage state={model.state(item)}/>
    <Icon name="right" size={15}/>
  </button>;
}

export function Relatives({ item, model, open, createChild }) {
  const parent = model.byId.get(item.parentId);
  const next = childKind(item.kind);
  if (!next && !parent) return null;
  const children = model.byParent.get(item.id) ?? [];
  const closed = children.filter(child => model.state(child).category === "closed").length;
  return <nav className="backlog-relatives" aria-label="待辦階層">
    {parent && <div>
      <h3>上層項目</h3>
      <Relative item={parent} model={model} open={open} parent/>
    </div>}
    {next && <div>
      <div className="child-heading">
        <h3>子項目 <span>{children.length}</span></h3>
        {createChild && <button className="child-create" onClick={() => createChild(item)}>
          <Icon name="plus" size={15}/>新增 {next}
        </button>}
      </div>
      {children.length ? <>
        <div className="child-progress">
          <span>已關閉 {closed} / {children.length}</span>
          <progress aria-label="已關閉的直屬子項目" value={closed} max={children.length}/>
        </div>
        <ul aria-label={"下層 " + next}>
          {children.map(child => <li key={child.id}>
            <Relative item={child} model={model} open={open}/>
          </li>)}
        </ul>
      </> : <p>尚無 {next}</p>}
    </div>}
  </nav>;
}

const dragType = "application/x-workflow-board-priority";

// The move command takes the next sibling. Compute it against the original order.
function insertion(event, source, target, siblings) {
  if (source.id === target.id || source.parentId !== target.parentId) return null;
  const { top, height } = event.currentTarget.getBoundingClientRect();
  const offset = (event.clientY - top) / height;
  const index = siblings.indexOf(target);
  const current = siblings.indexOf(source);
  const after = offset > 0.55 || (offset >= 0.45 && current < index);
  const beforeId = after ? siblings[index + 1]?.id ?? null : target.id;
  if (beforeId === source.id || beforeId === (siblings[current + 1]?.id ?? null)) return null;
  return { target: target.id, side: after ? "after" : "before", beforeId };
}

export function BacklogTree({ model, selectedId, open, counts, createChild, run, blocked, revision }) {
  const [collapsed, setCollapsed] = useState(new Set());
  const [drag, setDrag] = useState(null);
  const [marker, setMarker] = useState(null);
  const [notice, setNotice] = useState("");
  const source = !blocked && drag?.revision === revision && model.byId.get(drag.id);
  const expandable = [...model.byParent.keys()].filter(Boolean);
  const sortable = createChild && [...model.byParent.values()].some(siblings => siblings.length > 1);
  const allCollapsed = expandable.length > 0 && expandable.every(id => collapsed.has(id));

  // The details pane, a new child and browser history can all select a hidden row.
  useLayoutEffect(() => {
    if (!selectedId) return;
    setCollapsed(previous => {
      if (!previous.size) return previous;
      const next = new Set(previous);
      for (let id = model.byId.get(selectedId)?.parentId; id; id = model.byId.get(id)?.parentId)
        next.delete(id);
      return next.size === previous.size ? previous : next;
    });
  }, [selectedId, model]);

  function toggle(id) {
    const next = new Set(collapsed);
    if (!next.delete(id)) next.add(id);
    setCollapsed(next);
  }
  function clearDrag() {
    setDrag(null);
    setMarker(null);
  }
  function preview(event, item, siblings) {
    if (!source || !event.dataTransfer.types.includes(dragType)) return;
    event.preventDefault();
    const position = insertion(event, source, item, siblings);
    event.dataTransfer.dropEffect = position ? "move" : "none";
    setMarker(position);
  }
  async function drop(event, item, siblings) {
    event.preventDefault();
    clearDrag();
    if (!source || event.dataTransfer.getData(dragType) !== source.id) return;
    const position = insertion(event, source, item, siblings);
    if (position && await run("move", { itemId: source.id, beforeId: position.beforeId }))
      setNotice("已調整「" + source.displayName + "」的同層順序。");
  }

  function rows(siblings, depth) {
    return <ul className="tree">
      {siblings.map(item => {
        const children = model.byParent.get(item.id);
        const expanded = !collapsed.has(item.id);
        const next = childKind(item.kind);
        const draggable = Boolean(createChild && !blocked && siblings.length > 1);
        return <li key={item.id} data-insert={marker?.target === item.id ? marker.side : undefined}>
          <div className="tree-row" style={{ "--depth": depth }}
            data-selected={selectedId === item.id || undefined}
            data-dragging={source?.id === item.id || undefined}
            onDragOver={e => preview(e, item, siblings)}
            onDragLeave={e => { if (!e.currentTarget.contains(e.relatedTarget)) setMarker(null); }}
            onDrop={e => drop(e, item, siblings)}>
            {children ? <button className="tree-toggle" onClick={() => toggle(item.id)}
              aria-expanded={expanded} aria-label={(expanded ? "收合 " : "展開 ") + item.displayName}>
              <Icon name={expanded ? "down" : "right"} size={16}/>
            </button> : <span className="tree-spacer"/>}
            <button className="backlog-pick" aria-label={item.displayName} data-card-id={item.id}
              aria-current={selectedId === item.id ? "true" : undefined}
              onClick={() => open(item)} draggable={draggable}
              onDragStart={e => {
                if (!draggable) return e.preventDefault();
                e.dataTransfer.effectAllowed = "move";
                e.dataTransfer.setData(dragType, item.id);
                setNotice("");
                setDrag({ id: item.id, revision });
              }} onDragEnd={clearDrag}>
              <Kind kind={item.kind}/>
              <span className="pick-title">{item.title}
                {children && <span className="child-count" title={children.length + " 個直屬子項目"}>
                  <Icon name="tree" size={13}/>{children.length}
                </span>}
                {item.createdLabel && <small className="same-title">{item.createdLabel}</small>}
              </span>
              <span className="pick-sprint">{model.sprint(item)}</span>
              {counts && <span className="pick-links" title="關聯工作流數">
                <Icon name="link" size={14}/>{counts.get(item.id) ?? 0}
              </span>}
              <Stage state={model.state(item)}/>
            </button>
            {createChild && (next ? <button className="tree-add" onClick={() => createChild(item)}
              title={"新增 " + next} aria-label={"在「" + item.displayName + "」下新增 " + next}>
              <Icon name="plus" size={17}/>
            </button> : <span className="tree-spacer"/>)}
          </div>
          {children && expanded && rows(children, depth + 1)}
        </li>;
      })}
    </ul>;
  }
  return <div className="hierarchy">
    <div className="tree-tools">
      <div className="backlog-legend">
        {kinds.map(k => <span key={k}><Kind kind={k}/>{k}</span>)}
      </div>
      {expandable.length > 0 && <button className="item-link"
        onClick={() => setCollapsed(new Set(allCollapsed ? [] : expandable))}>
        <Icon name={allCollapsed ? "down" : "right"} size={14}/>{allCollapsed ? "全部展開" : "全部收合"}
      </button>}
    </div>
    <div role="status" className="tree-hint">
      {sortable && (source ? "放在標線處調整順序，僅限同層項目。" : notice || "拖曳同層項目可調整順序。")}
    </div>
    {rows(model.byParent.get(null), 0)}
  </div>;
}
