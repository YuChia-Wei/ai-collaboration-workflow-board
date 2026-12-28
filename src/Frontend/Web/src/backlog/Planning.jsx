import React, { useState } from "react";
import { kinds } from "./ItemForm";

function FlowForm({ kind, flow, run, canPlan }) {
  const [draft, setDraft] = useState(() => structuredClone(flow));
  const [newId, setNewId] = useState("");
  const [newLabel, setNewLabel] = useState("");
  const [from, setFrom] = useState(flow.initial),
    [to, setTo] = useState(
      flow.states.find((s) => s.id !== flow.initial)?.id || flow.initial,
    );
  const [mode, setMode] = useState("normal");
  const names = (id) => draft.states.find((s) => s.id === id)?.label ?? id;
  const options = draft.states.map((s) => (
    <option value={s.id} key={s.id}>
      {s.label}
    </option>
  ));
  function updateState(id, patch) {
    setDraft({
      ...draft,
      states: draft.states.map((s) => (s.id === id ? { ...s, ...patch } : s)),
    });
  }
  function removeState(id) {
    const states = draft.states.filter((s) => s.id !== id);
    setDraft({
      ...draft,
      states,
      transitions: draft.transitions.filter(
        (e) => e.from !== id && e.to !== id,
      ),
    });
    if (from === id) setFrom(draft.initial);
    if (to === id) setTo(draft.initial);
  }
  return (
    <section>
      <h2>{kind} 狀態流程</h2>
      <label>
        初始階段
        <select
          disabled={!canPlan}
          value={draft.initial}
          onChange={(e) => setDraft({ ...draft, initial: e.target.value })}
        >
          {options}
        </select>
      </label>
      <h3>階段</h3>
      {draft.states.map((s) => (
        <div className="fields flow-row" key={s.id}>
          <code>{s.id}</code>
          <label>
            顯示名稱
            <input
              disabled={!canPlan}
              value={s.label}
              maxLength={100}
              onChange={(e) => updateState(s.id, { label: e.target.value })}
            />
          </label>
          <label>
            分類
            <select
              disabled={!canPlan}
              value={s.category}
              onChange={(e) => updateState(s.id, { category: e.target.value })}
            >
              <option value="open">開啟</option>
              <option value="closed">結束</option>
            </select>
          </label>
          {canPlan && (
            <button
              className="subtle"
              disabled={s.id === draft.initial}
              onClick={() => removeState(s.id)}
            >
              移除階段
            </button>
          )}
        </div>
      ))}
      {canPlan && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            setDraft({
              ...draft,
              states: [
                ...draft.states,
                { id: newId, label: newLabel, category: "open" },
              ],
            });
            setNewId("");
            setNewLabel("");
          }}
        >
          <div className="fields">
            <label>
              新階段識別
              <input
                required
                pattern="[a-z][a-z0-9_\-]*"
                maxLength={64}
                value={newId}
                onChange={(e) => setNewId(e.target.value)}
              />
            </label>
            <label>
              新階段名稱
              <input
                required
                maxLength={100}
                value={newLabel}
                onChange={(e) => setNewLabel(e.target.value)}
              />
            </label>
            <button disabled={draft.states.some((s) => s.id === newId)}>
              加入階段
            </button>
          </div>
        </form>
      )}
      <h3>允許的轉換</h3>
      <ul className="edge-list">
        {draft.transitions.map((edge, i) => (
          <li key={edge.from + ":" + edge.to}>
            {names(edge.from)} → {names(edge.to)}{" "}
            {edge.mode === "bug_resolution" && "（Bug 處置）"}
            {canPlan && (
              <button
                className="subtle"
                onClick={() =>
                  setDraft({
                    ...draft,
                    transitions: draft.transitions.filter((_, j) => i !== j),
                  })
                }
              >
                移除轉換
              </button>
            )}
          </li>
        ))}
      </ul>
      {canPlan && (
        <>
          <div className="fields">
            <label>
              起點
              <select value={from} onChange={(e) => setFrom(e.target.value)}>
                {options}
              </select>
            </label>
            <label>
              終點
              <select value={to} onChange={(e) => setTo(e.target.value)}>
                {options}
              </select>
            </label>
            {kind === "Bug" && (
              <label>
                轉換類型
                <select value={mode} onChange={(e) => setMode(e.target.value)}>
                  <option value="normal">一般</option>
                  <option value="bug_resolution">Bug 處置</option>
                </select>
              </label>
            )}
            <button
              disabled={
                from === to ||
                draft.transitions.some((e) => e.from === from && e.to === to)
              }
              onClick={() =>
                setDraft({
                  ...draft,
                  transitions: [...draft.transitions, { from, to, mode }],
                })
              }
            >
              加入轉換
            </button>
          </div>
          <button
            className="save-flow"
            onClick={() => run("configureFlow", { kind, flow: draft })}
          >
            儲存狀態流程
          </button>
        </>
      )}
    </section>
  );
}

export function Flows(props) {
  const [kind, setKind] = useState("Epic");
  return (
    <>
      <label className="filter">
        工作類型
        <select value={kind} onChange={(e) => setKind(e.target.value)}>
          {kinds.map((k) => (
            <option key={k}>{k}</option>
          ))}
        </select>
      </label>
      <FlowForm
        key={kind + props.board.revision}
        {...props}
        kind={kind}
        flow={props.board.flows[kind]}
      />
    </>
  );
}
