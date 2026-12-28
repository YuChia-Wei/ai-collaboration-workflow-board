import React, { useState } from "react";

export const parents = {
  Epic: null,
  Feature: "Epic",
  "User Story": "Feature",
  Task: "User Story",
  Bug: null,
};
export const kinds = Object.keys(parents);

export const childKind = kind => kinds.find(k => parents[k] === kind);

export function SprintPicker({ board, value }) {
  return <label>
    Sprint
    <select name="sprint" defaultValue={value ?? ""}>
      <option value="">未排期</option>
      {board.sprints.map((s) => (
        <option key={s.id} value={s.id}>{s.name}</option>
      ))}
    </select>
  </label>;
}

export function ItemForm({ board, item, parent, initialKind, run, onDone }) {
  const [kind, setKind] = useState(item?.kind ?? childKind(parent?.kind) ?? initialKind ?? "Epic");
  const [chosenParent, setChosenParent] = useState("");
  const [epic, setEpic] = useState("");
  const parentKind = !item && !parent && parents[kind];
  const candidates = parentKind ? board.items.filter(i => i.kind === parentKind) : [];
  const epics = board.items.filter(i => i.kind === "Epic");
  const needsFeature = parentKind === "Feature" && (chosenParent === "new" || !candidates.length);
  const needsEpic = needsFeature && (epic === "new" || !epics.length);
  const isBug = kind === "Bug";
  async function submit(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const values = new FormData(form);
    const data = {
      itemId: item?.id ?? crypto.randomUUID(),
      title: values.get("title").trim(),
      description: values.get("description").trim(),
      sprintId: values.get("sprint") || null,
    };
    let type = item ? "edit" : "create";
    if (needsFeature) {
      type = "createStoryWithParents";
      data.epicId = needsEpic ? crypto.randomUUID() : epic;
      if (needsEpic) data.epicTitle = values.get("epicTitle").trim();
      data.featureId = crypto.randomUUID();
      data.featureTitle = values.get("featureTitle").trim();
    } else {
      if (!item) Object.assign(data, { kind, parentId: parent?.id ?? (chosenParent || null) });
      data.expectedBehavior = isBug ? values.get("expected").trim() : "";
      data.actualBehavior = isBug ? values.get("actual").trim() : "";
      data.relatedStoryId = isBug ? values.get("story") || null : null;
    }
    if (await run(type, data)) {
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
        {parent && <p className="parent-preview">上層 · {parent.displayName}</p>}
        {!item && !parent && (
          <label>
            類型
            <select value={kind} onChange={(e) => { setKind(e.target.value); setChosenParent(""); setEpic(""); }}>
              {kinds.filter(k => !parents[k] || k === "User Story" || board.items.some(i => i.kind === parents[k])).map((k) => (
                <option key={k}>{k}</option>
              ))}
            </select>
          </label>
        )}
        <SprintPicker board={board} value={item?.sprintId} />
      </div>
      {parentKind && candidates.length > 0 && <label>
        所屬 {parentKind}
        <select required value={chosenParent} onChange={e => setChosenParent(e.target.value)}>
          <option value="">選擇 {parentKind}</option>
          {candidates.map(i => <option key={i.id} value={i.id}>{i.displayName}</option>)}
          {kind === "User Story" && <option value="new">＋ 一併建立 Feature</option>}
        </select>
      </label>}
      {needsFeature && <fieldset className="story-parents">
        <legend>一併建立上層需求</legend>
        <p>User Story 隸屬於 Feature。填寫缺少的上層，送出時一起建立。Sprint 只指派給這張 User Story。</p>
        {epics.length > 0 && <label>所屬 Epic
          <select required value={epic} onChange={e => setEpic(e.target.value)}>
            <option value="">選擇 Epic</option>
            {epics.map(i => <option key={i.id} value={i.id}>{i.displayName}</option>)}
            <option value="new">＋ 一併建立 Epic</option>
          </select>
        </label>}
        {needsEpic && <label>Epic 名稱
          <input name="epicTitle" maxLength={300} required pattern=".*\S.*" placeholder="例如，線上預約"/>
        </label>}
        <label>Feature 名稱
          <input name="featureTitle" maxLength={300} required pattern=".*\S.*" placeholder="例如，時段查詢"/>
        </label>
      </fieldset>}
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
                    {i.displayName}
                  </option>
                ))}
            </select>
          </label>
        </>
      )}
      <button className="primary">{item ? "儲存修改" : "建立需求"}</button>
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
                    {i.displayName}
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
