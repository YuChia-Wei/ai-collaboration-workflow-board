import React, { useState } from "react";

export const parents = {
  Epic: null,
  Feature: "Epic",
  "User Story": "Feature",
  Task: "User Story",
  Bug: null,
};
export const kinds = Object.keys(parents);

export function ItemForm({ board, item, run, onDone }) {
  const [kind, setKind] = useState(item?.kind ?? "Epic");
  const isBug = kind === "Bug";
  const parentKind = parents[kind];
  async function submit(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const values = new FormData(form);
    const data = {
      itemId: item?.id ?? crypto.randomUUID(),
      title: values.get("title").trim(),
      description: values.get("description").trim(),
      sprintId: values.get("sprint") || null,
      expectedBehavior: isBug ? values.get("expected").trim() : "",
      actualBehavior: isBug ? values.get("actual").trim() : "",
      relatedStoryId: isBug ? values.get("story") || null : null,
    };
    if (!item)
      Object.assign(data, { kind, parentId: values.get("parent") || null });
    if (await run(item ? "edit" : "create", data)) {
      if (!item) {
        form.reset();
        setKind("Epic");
      }
      onDone?.(data.itemId);
    }
  }
  return (
    <form onSubmit={submit}>
      <div className="fields">
        {!item && (
          <label>
            類型
            <select value={kind} onChange={(e) => setKind(e.target.value)}>
              {kinds.map((k) => (
                <option key={k}>{k}</option>
              ))}
            </select>
          </label>
        )}
        {!item && parentKind && (
          <label>
            父項目
            <select key={kind} name="parent" required defaultValue="">
              <option value="">選擇 {parentKind}</option>
              {board.items
                .filter((i) => i.kind === parentKind)
                .map((i) => (
                  <option key={i.id} value={i.id}>
                    {i.title}
                  </option>
                ))}
            </select>
          </label>
        )}
        <label>
          Sprint
          <select name="sprint" defaultValue={item?.sprintId ?? ""}>
            <option value="">未排期</option>
            {board.sprints.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
        </label>
      </div>
      <label>
        標題
        <input
          required
          name="title"
          maxLength={300}
          defaultValue={item?.title}
        />
      </label>
      <label>
        說明
        <textarea
          name="description"
          rows="2"
          maxLength={4000}
          defaultValue={item?.description}
        />
      </label>
      {isBug && (
        <>
          <div className="fields">
            <label>
              預期行為
              <textarea
                required
                maxLength={4000}
                name="expected"
                defaultValue={item?.expectedBehavior}
              />
            </label>
            <label>
              實際行為
              <textarea
                required
                maxLength={4000}
                name="actual"
                defaultValue={item?.actualBehavior}
              />
            </label>
          </div>
          <label>
            相關 User Story
            <select name="story" defaultValue={item?.relatedStoryId ?? ""}>
              <option value="">無</option>
              {board.items
                .filter((i) => i.kind === "User Story")
                .map((i) => (
                  <option key={i.id} value={i.id}>
                    {i.title}
                  </option>
                ))}
            </select>
          </label>
        </>
      )}
      <button>{item ? "儲存修改" : "新增待辦"}</button>
    </form>
  );
}

export function TransitionForm({ board, item, run, target }) {
  const flow = board.flows[item.kind];
  const edges = flow.transitions.filter((e) => e.from === item.stateId);
  const [to, setTo] = useState(target || edges[0]?.to || "");
  const [mode, setMode] = useState("duplicate");
  const selected = edges.find((e) => e.to === to);
  const resolution = selected?.mode === "bug_resolution";
  async function submit(event) {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    await run("transition", {
      itemId: item.id,
      toState: to,
      reason: data.get("reason") || "",
      resolution: resolution ? mode : null,
      originalId:
        resolution && mode === "duplicate" ? data.get("original") : null,
    });
  }
  if (!edges.length) return null;
  return (
    <form onSubmit={submit}>
      <div className="fields">
        <label>
          目標階段
          <select value={to} onChange={(e) => setTo(e.target.value)}>
            {edges.map((edge) => (
              <option key={edge.to} value={edge.to}>
                {flow.states.find((s) => s.id === edge.to)?.label}
              </option>
            ))}
          </select>
        </label>
        {resolution && (
          <label>
            處置
            <select value={mode} onChange={(e) => setMode(e.target.value)}>
              <option value="duplicate">重複</option>
              <option value="wont_fix">不修正</option>
            </select>
          </label>
        )}
        {resolution && mode === "duplicate" && (
          <label>
            原始 Bug
            <select name="original" required defaultValue="">
              <option value="">選擇 Bug</option>
              {board.items
                .filter((i) => i.kind === "Bug" && i.id !== item.id)
                .map((i) => (
                  <option value={i.id} key={i.id}>
                    {i.title}
                  </option>
                ))}
            </select>
          </label>
        )}
      </div>
      <label>
        轉換原因
        <input name="reason" maxLength={4000} required={resolution} />
      </label>
      <button>確認轉換</button>
    </form>
  );
}
