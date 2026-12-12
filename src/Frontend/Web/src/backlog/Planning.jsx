import React, { useState } from "react";
import { kinds } from "./ItemForm";

const days = [
  "星期一",
  "星期二",
  "星期三",
  "星期四",
  "星期五",
  "星期六",
  "星期日",
];

export function Sprints({ board, run, canPlan }) {
  const { sprintSettings: cadence, sprints, items } = board;
  return (
    <>
      <section>
        <h2>Sprint 行事曆</h2>
        <p>
          每 {cadence.durationWeeks} 週一個 Sprint，從
          {days[cadence.startWeekday - 1]}開始。
        </p>
        {sprints.length ? (
          <ol className="sprint-list">
            {sprints.map((s) => (
              <li key={s.id}>
                <strong>{s.name}</strong>
                <span>
                  {s.startDate} — {s.endDate}
                </span>
                <span>
                  {items.filter((i) => i.sprintId === s.id).length} 項待辦
                </span>
              </li>
            ))}
          </ol>
        ) : (
          <p className="empty">尚未規劃 Sprint。</p>
        )}
      </section>
      {canPlan && (
        <>
          <section>
            <h2>建立 Sprint</h2>
            <form
              onSubmit={async (e) => {
                e.preventDefault();
                const form = e.currentTarget,
                  v = new FormData(form);
                if (
                  await run("createSprint", {
                    sprintId: crypto.randomUUID(),
                    name: v.get("name"),
                    startDate: v.get("date"),
                  })
                )
                  form.reset();
              }}
            >
              <div className="fields">
                <label>
                  Sprint 名稱
                  <input required name="name" maxLength={160} />
                </label>
                <label>
                  開始日期
                  <input required type="date" name="date" />
                </label>
              </div>
              <button>建立 Sprint</button>
            </form>
          </section>
          <section>
            <h2>規劃週期</h2>
            <form
              onSubmit={(e) => {
                e.preventDefault();
                const v = new FormData(e.currentTarget);
                run("configureSprints", {
                  durationWeeks: Number(v.get("weeks")),
                  startWeekday: Number(v.get("day")),
                });
              }}
            >
              <div className="fields">
                <label>
                  週數
                  <select defaultValue={cadence.durationWeeks} name="weeks">
                    {[1, 2, 3, 4].map((n) => (
                      <option key={n}>{n}</option>
                    ))}
                  </select>
                </label>
                <label>
                  起始星期
                  <select name="day" defaultValue={cadence.startWeekday}>
                    {days.map((d, i) => (
                      <option value={i + 1} key={d}>
                        {d}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
              <button>儲存週期</button>
            </form>
          </section>
        </>
      )}
    </>
  );
}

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
      <h2>{kind} 工作流程</h2>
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
            儲存工作流程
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
