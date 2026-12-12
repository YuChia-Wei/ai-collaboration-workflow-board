import React, { useState } from "react";
import { initialScope, ItemChoice, ScopeEditor, ScopeSummary } from "./DeliveryScope.jsx";
import "./editor.css";

function TextField({ name, label, initial = "", optional = false, ...props }) {
  return <label>
    <span>{label}{optional && <small>（選填）</small>}</span>
    <input aria-label={label} name={name} defaultValue={initial} required={!optional} {...props} />
  </label>;
}

function EnvironmentChoice({ model, initial, primary, observe, fixed }) {
  const label = primary ? "主要環境" : "目標環境";
  const choices = model.environments.filter(env => observe || !env.retired);
  return <label>{label}
    <select aria-label={label} name={primary ? "primary_environment_id" : "environment_id"}
      required={!primary} disabled={fixed} defaultValue={choices.some(env => env.environment_id === initial) ? initial : ""}>
      <option value="">{primary ? "不指定" : "選擇環境"}</option>
      {choices.map(env => <option key={env.environment_id} value={env.environment_id}>
        {env.displayName}{env.retired ? "（已停用）" : ""}
      </option>)}
    </select>
  </label>;
}

function ApplicabilityFields({ items, itemId, model }) {
  const [selected, setSelected] = useState(itemId || "");
  return <>
    <p>文件或研究等不需部署的需求，仍可納入交付並保留歷史紀錄。</p>
    <ItemChoice name="item_id" items={items} value={selected} onChange={e => setSelected(e.target.value)} />
    <label>是否需要部署<select name="deployable" aria-label="是否需要部署" key={selected} disabled={!selected}
      defaultValue={model.applicability[selected] === false ? "no" : "yes"}>
      <option value="yes">需要部署</option><option value="no">不需要部署</option>
    </select></label>
  </>;
}

function EvidenceFields({ type, kind }) {
  const observe = type === "observe";
  const label = observe ? "查核證據" : type === "record" ? "交付證據" : "部署證據";
  return <>
    <label>
      <span>{label}{kind && <small>（需提供{kind}）</small>}</span>
      <textarea aria-label={label} name="evidence" required rows={2} maxLength={2000}
        placeholder={observe ? "例如環境版本頁面的查核紀錄" : kind ? "例如簽收紀錄或文件連結" : "例如部署報告連結或失敗原因"} />
    </label>
    <label>
      <span>{observe ? "查核時間" : "發生時間"}<small>（本地時間，留白使用現在時間）</small></span>
      <input aria-label={observe ? "查核時間" : "發生時間"} name="occurred_at" type="datetime-local" step="0.001" />
    </label>
  </>;
}

function HandoffFields({ model, handoff, recipient }) {
  const requiredRecipient = model.policy.recipient;
  const locked = handoff && model.attempts.some(a => a.handoff_id === handoff.handoff_id);
  return <>
    {handoff ? <ScopeSummary title="本次交付範圍" scope={handoff.scope} /> :
      <p>逐項列出要交付的成果，至少包含一項。實際交付後，再補上對象、版本與證據。</p>}
    <div className="de-pair">
      <TextField name="recipient" label="交付對象" maxLength={160} optional={!handoff}
        initial={requiredRecipient || handoff?.recipient || recipient} readOnly={Boolean(requiredRecipient)}
        placeholder="例如客戶甲" />
      <TextField name="artifact" label="交付版本" maxLength={300} optional={!handoff}
        initial={handoff?.artifact} readOnly={locked} placeholder="例如 board:2.4.0" />
    </div>
    {requiredRecipient && <p>交付設定已指定對象為「{requiredRecipient}」。
      {handoff?.recipient && handoff.recipient !== requiredRecipient && <>草案原列「{handoff.recipient}」，請核對實際收件人。</>}
    </p>}
    {locked && <p>這份草案已有部署紀錄，交付版本已鎖定。</p>}
    {handoff && <EvidenceFields type="record" kind={model.policy.evidence_kind} />}
  </>;
}

function AttemptFields({ model, context }) {
  const { handoff, attempt, mode, environmentId } = context;
  const retry = mode === "retry";
  return <>
    <p>{retry ? "重試沿用前次失敗的環境與版本。" :
      mode === "rollback" ? <>先前部署了 {attempt.artifact}。請填寫回復後的目標版本及受影響的需求。</> :
      handoff ? "沿用這次交付的版本與範圍。可將部分需求延後部署。" : "只記錄已執行的部署，不會啟動部署。"}
      儲存後可再查核環境中的實際版本。</p>
    <div className="de-pair">
      <EnvironmentChoice model={model} initial={attempt?.environment_id || environmentId || model.policy.primary_environment_id}
        fixed={Boolean(attempt)} />
      <TextField name="artifact" label="部署版本" maxLength={300}
        initial={retry ? attempt.artifact : handoff?.artifact} readOnly={Boolean(handoff) || retry} placeholder="例如 board:2.4.0" />
    </div>
    <label>部署結果<select name="result" aria-label="部署結果" defaultValue="" required>
      <option value="">選擇實際結果</option><option value="succeeded">成功</option><option value="failed">失敗</option>
    </select></label>
  </>;
}

function ObservationFields({ model, context: { attempt, environmentId } }) {
  return <>
    <p>{attempt && <>前次部署版本為 {attempt.artifact}。</>}請填入從環境實際查到的版本，即使它和部署版本不同。</p>
    <div className="de-pair">
      <EnvironmentChoice model={model} observe fixed={Boolean(attempt)}
        initial={attempt?.environment_id || environmentId || model.policy.primary_environment_id} />
      <TextField name="artifact" label="實際版本" maxLength={300} placeholder="例如 board:2.3.0" />
    </div>
    <EvidenceFields type="observe" />
  </>;
}

export function DeliveryEditor({ type, model, items, itemId, context = {}, submit }) {
  const { handoff, attempt, mode = "deploy", environmentId } = context;
  const env = model.environments.find(e => e.environment_id === environmentId);
  const primary = env && env.environment_id === model.policy.primary_environment_id;
  const deploying = type === "attempt";
  const retry = deploying && mode === "retry";
  const choices = deploying ? items.filter(item => model.applicability[item.id] !== false) : items;
  const previousScope = deploying ? (handoff || attempt)?.scope : null;
  const skipped = previousScope?.filter(s => s.included && model.applicability[s.item_id] === false);
  const source = previousScope?.filter(s => s.included
    ? model.applicability[s.item_id] !== false : mode !== "rollback");
  const [id] = useState(() => crypto.randomUUID());
  const [error, setError] = useState("");
  const [rows, setRows] = useState(() => initialScope(choices, itemId, source));
  const actions = {
    environment: env ? "儲存環境" : "新增環境", policy: "儲存交付設定", applicability: "儲存部署設定",
    draft: "儲存草案", record: "確認交付", attempt: "儲存部署紀錄", observe: "儲存環境紀錄"
  };

  function send(event) {
    event.preventDefault();
    const payload = Object.fromEntries(new FormData(event.currentTarget));
    if (payload.artifact && (payload.artifact !== payload.artifact.trim() || /(?:^|[:/@#])(?:latest|head|main|master)$/i.test(payload.artifact))) {
      setError("請填寫確切版本，例如 board:2.4.0。不可使用 latest 等浮動標記或前後空白。");
      return;
    }
    if (type === "draft" || deploying) {
      if (!rows.some(row => row.included)) {
        setError("請至少包含一項成果，不能全部延期。");
        return;
      }
      payload.scope = rows.map(({ item_id, outcome, included, coverage }) => ({ item_id, outcome, included, coverage }));
    }
    if ("occurred_at" in payload) {
      payload.occurred_at = payload.occurred_at ? new Date(payload.occurred_at).toISOString() : new Date().toISOString();
    }
    if (type === "environment") {
      payload.environment_id = env?.environment_id || id;
      payload.retired = payload.retired === "on";
    }
    if (type === "policy" && !payload.primary_environment_id) payload.primary_environment_id = null;
    if (type === "applicability") payload.deployable = payload.deployable === "yes";
    if (type === "draft") payload.handoff_id = id;
    if (type === "record") {
      payload.handoff_id = handoff.handoff_id;
      payload.evidence_kind = model.policy.evidence_kind;
    }
    if (attempt) payload.environment_id = attempt.environment_id;
    if (type === "observe") payload.observation_id = id;
    if (deploying) {
      if (mode === "rollback" && payload.artifact === attempt.artifact) {
        setError("回復時，請填寫與先前部署不同的目標版本。");
        return;
      }
      payload.attempt_id = id;
      payload.mode = mode;
      payload.previous_id = attempt?.attempt_id ?? null;
      if (mode === "deploy" && handoff) payload.handoff_id = handoff.handoff_id;
    }
    setError("");
    submit(type, payload);
  }

  if (deploying && handoff && !handoff.artifact) return <p role="alert">請先確認交付並補上版本。</p>;
  if (deploying && attempt && !model.environments.some(e => e.environment_id === attempt.environment_id && !e.retired)) {
    return <p role="alert">先前的目標環境已停用，請先在設定中啟用。</p>;
  }
  if (deploying && (!choices.length || (source && !source.some(s => s.included)))) {
    return <p role="alert">目前沒有可部署的需求。請先檢查需求的部署設定。</p>;
  }
  return <form className="delivery-editor" onSubmit={send} onChange={() => setError("")}>
    {type === "environment" && <>
      <p>每個環境分開追蹤版本與部署紀錄。不同客戶的驗收環境可各自建立。</p>
      <TextField name="name" label="環境名稱" initial={env?.name} maxLength={160} placeholder="例如客戶甲 UAT" />
      <TextField name="purpose" label="用途" initial={env?.purpose} maxLength={300} optional placeholder="例如上線前驗收" />
      {env && <>
        <label className="de-retire"><input type="checkbox" name="retired" defaultChecked={env.retired} disabled={primary} />停用環境</label>
        <p>{primary ? "如需停用，請先變更交付設定中的主要環境。" : "停用後保留歷史紀錄，無法新增部署紀錄。"}</p>
      </>}
    </>}
    {type === "policy" && <>
      <EnvironmentChoice model={model} primary initial={model.policy.primary_environment_id} />
      <TextField name="recipient" label="指定交付對象" initial={model.policy.recipient} optional maxLength={160} />
      <p>指定後，每次確認交付都必須交給這個對象。留白可逐次指定。</p>
      <TextField name="evidence_kind" label="必要證據類別" initial={model.policy.evidence_kind} maxLength={160} />
    </>}
    {type === "applicability" && <ApplicabilityFields items={items} model={model} itemId={itemId} />}
    {(type === "draft" || type === "record") && <HandoffFields model={model} handoff={handoff} recipient={context.recipient} />}
    {deploying && <AttemptFields model={model} context={context} />}
    {skipped?.length > 0 && <p>已略過不需要部署的需求「{skipped.map(s => s.title).join("」、「")}」。</p>}
    {retry ? <ScopeSummary title="重試範圍" scope={source} /> :
      (type === "draft" || deploying) && <ScopeEditor items={choices} rows={rows} setRows={setRows}
        source={handoff && source} restoring={mode === "rollback"} />}
    {deploying && <EvidenceFields type="attempt" />}
    {type === "observe" && <ObservationFields model={model} context={context} />}
    {error && <p role="alert">{error}</p>}
    <div className="de-submit"><button type="submit" className="primary">{actions[type]}</button></div>
  </form>;
}
