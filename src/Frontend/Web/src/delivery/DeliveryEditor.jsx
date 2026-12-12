import React, { useState } from "react";

const commands = {
  environment: "設定環境", policy: "交付政策", applicability: "部署適用性",
  draft: "建立交付草案", record: "確認交付", attempt: "登錄部署嘗試", observe: "登錄環境讀回"
};

function TextField({ name, label, initial = "", optional = false, ...props }) {
  return <label>{label}<input name={name} defaultValue={initial} required={!optional} {...props} /></label>;
}

function ScopeEditor({ items, selected, rows, setRows }) {
  function update(index, field, value) {
    setRows(rows.map((row, i) => i === index ? { ...row, [field]: value } : row));
  }
  function add() {
    const item = items.find(i => i.id === selected && !rows.some(r => r.item_id === i.id))
      ?? items.find(i => !rows.some(r => r.item_id === i.id));
    if (item) setRows([...rows, { item_id: item.id, outcome: "", included: true, coverage: "partial" }]);
  }
  return <fieldset><legend>成果範圍</legend>
    {rows.map((row, index) => <div className="delivery-scope" key={index}>
      <label>待辦<select value={row.item_id} onChange={e => update(index, "item_id", e.target.value)}>
        {items.filter(i => i.id === row.item_id || !rows.some(r => r.item_id === i.id)).map(i =>
          <option key={i.id} value={i.id}>{i.title}</option>)}</select></label>
      <label>範圍<select aria-label="範圍" value={row.included ? row.coverage : "deferred"} onChange={e => {
        const value = e.target.value;
        setRows(rows.map((r, i) => i === index ? { ...r, included: value !== "deferred", coverage: value === "full" ? "full" : "partial" } : r));
      }}><option value="partial">部分成果</option><option value="full">整項成果</option><option value="deferred">延期</option></select></label>
      <label>{row.included ? "包含的成果" : "延期原因"}<input required maxLength={1000} value={row.outcome} onChange={e => update(index, "outcome", e.target.value)} /></label>
      <button type="button" onClick={() => setRows(rows.filter((_, i) => i !== index))}>移除此項</button>
    </div>)}
    <button type="button" disabled={rows.length >= Math.min(30, items.length)} onClick={add}>加入待辦</button>
  </fieldset>;
}

function Entry({ type, model, items, itemId, submit }) {
  const first = items.find(i => i.id === itemId) || items[0];
  const [rows, setRows] = useState(first ? [{ item_id: first.id, outcome: "", included: true, coverage: "partial" }] : []);
  const [mode, setMode] = useState("deploy");
  const [envId, setEnvId] = useState("");
  const [draftId, setDraftId] = useState("");
  const [error, setError] = useState("");
  const [id] = useState(() => crypto.randomUUID());
  const draft = model.handoffs.find(h => h.handoff_id === draftId);
  const env = model.environments.find(e => e.environment_id === envId);
  const scoped = ["draft", "attempt"].includes(type);
  const hasTime = ["record", "attempt", "observe"].includes(type);

  function send(event) {
    event.preventDefault();
    const payload = Object.fromEntries(new FormData(event.currentTarget));
    if (scoped) {
      if (!rows.some(r => r.included)) { setError("請至少納入一項成果。"); return; }
      payload.scope = rows;
    }
    if (hasTime) payload.occurred_at = payload.occurred_at ? new Date(payload.occurred_at).toISOString() : new Date().toISOString();
    if (type === "environment") payload.retired = payload.retired === "on";
    if (type === "applicability") payload.deployable = payload.deployable === "yes";
    if (type === "policy" && !payload.primary_environment_id) payload.primary_environment_id = null;
    if (type === "attempt" && mode === "deploy") payload.previous_id = null;
    setError("");
    submit(type, payload);
  }

  return <form className="delivery-form" onSubmit={send}>
    {type === "environment" && <>
      <label>編輯環境<select value={envId} onChange={e => setEnvId(e.target.value)}><option value="">新增環境</option>
        {model.environments.map(e => <option key={e.environment_id} value={e.environment_id}>{e.name}</option>)}</select></label>
      <div key={envId}><TextField name="environment_id" label="環境識別" initial={envId || id} readOnly={Boolean(envId)} />
        <TextField name="name" label="環境名稱" initial={env?.name} /><TextField name="purpose" label="用途" initial={env?.purpose} optional />
        <label><input type="checkbox" name="retired" defaultChecked={env?.retired} />停用環境</label></div>
    </>}
    {type === "policy" && <>
      <label>主要環境<select name="primary_environment_id" defaultValue={model.policy.primary_environment_id || ""}><option value="">未選擇</option>
        {model.environments.filter(e => !e.retired).map(e => <option key={e.environment_id} value={e.environment_id}>{e.name}</option>)}</select></label>
      <TextField name="recipient" label="預設受領對象" initial={model.policy.recipient} optional />
      <TextField name="evidence_kind" label="必要證據類別" initial={model.policy.evidence_kind} />
    </>}
    {type === "applicability" && <>
      <label>待辦<select name="item_id" required defaultValue={first?.id}>{items.map(i => <option key={i.id} value={i.id}>{i.title}</option>)}</select></label>
      <label>部署適用性<select name="deployable"><option value="yes">適用</option><option value="no">不適用</option></select></label>
    </>}
    {type === "draft" && <TextField name="handoff_id" label="草案識別" initial={id} />}
    {type === "record" && <label>交付草案<select aria-label="交付草案" name="handoff_id" required value={draftId} onChange={e => setDraftId(e.target.value)}>
      <option value="">請選擇草案</option>{model.handoffs.filter(h => h.status === "draft").map(h =>
        <option key={h.handoff_id} value={h.handoff_id}>{h.handoff_id} · {h.scope.map(s => s.title).join("、")}</option>)}</select></label>}
    {["draft", "record"].includes(type) && <div key={draftId}>
      <TextField name="recipient" label="受領對象" optional={type === "draft"} initial={draft?.recipient || model.policy.recipient} />
      <TextField name="artifact" label="確切產物" optional={type === "draft"} initial={draft?.artifact} />
      {type === "record" && <TextField name="evidence_kind" label="證據類別" initial={model.policy.evidence_kind} />}
    </div>}
    {["attempt", "observe"].includes(type) && <>
      <label>目標環境<select name="environment_id" required value={envId} onChange={e => setEnvId(e.target.value)}>
        <option value="">請選擇環境</option>{model.environments.filter(e => type === "observe" || !e.retired).map(e =>
          <option key={e.environment_id} value={e.environment_id}>{e.name}</option>)}</select></label>
      <TextField name={type === "observe" ? "observation_id" : "attempt_id"} label="紀錄識別" initial={id} />
      <TextField name="artifact" label="確切產物" placeholder="例如 board:2.4.0" />
    </>}
    {type === "attempt" && <>
      <label>操作<select name="mode" value={mode} onChange={e => setMode(e.target.value)}>
        <option value="deploy">部署</option><option value="retry">重試</option><option value="rollback">回復</option></select></label>
      {mode !== "deploy" && <label>先前嘗試<select name="previous_id" required key={envId+mode} defaultValue="">
        <option value="">請選擇嘗試</option>{model.attempts.filter(a => a.environment_id === envId && a.result === (mode === "retry" ? "failed" : "succeeded")).map(a =>
          <option key={a.attempt_id} value={a.attempt_id}>{a.attempt_id} · {a.artifact}</option>)}</select></label>}
      <label>結果<select name="result"><option value="succeeded">成功</option><option value="failed">失敗</option></select></label>
    </>}
    {hasTime && <><TextField name="evidence" label="證據" />
      <TextField name="occurred_at" label="發生時間（留白採現在時間）" type="datetime-local" step="0.001" optional /></>}
    {scoped && <ScopeEditor items={items} selected={itemId} rows={rows} setRows={setRows} />}
    {error && <p role="alert">{error}</p>}<button>{commands[type]}</button>
  </form>;
}

export function DeliveryEditor(props) {
  const [type, setType] = useState(() => Object.hasOwn(commands, props.initialType) ? props.initialType : "environment");
  return <section><h3>登錄交付與部署</h3>
    <label>操作<select aria-label="操作" value={type} onChange={e => setType(e.target.value)}>
      {Object.entries(commands).map(([value, label]) => <option key={value} value={value}>{label}</option>)}</select></label>
    <Entry key={type + props.model.revision + props.itemId} type={type} {...props} />
  </section>;
}
