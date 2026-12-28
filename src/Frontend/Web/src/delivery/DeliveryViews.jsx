import React, { useEffect, useRef } from "react";
import { Icon } from "../ui.jsx";
import { awaitingCheck, closureReminders } from "./closureReminders.js";

const localTime = new Intl.DateTimeFormat("zh-TW", {
  year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit",
  second: "2-digit", hourCycle: "h23"
});

function Time({ value }) {
  return <time dateTime={value} title={value}>{localTime.format(new Date(value))}</time>;
}

function backlogHref(itemId, kind) {
  const url = new URL(location.href);
  url.searchParams.set("board", "scrum");
  for (const name of ["deliveryItem", "deliveryAction", "deliveryView"]) url.searchParams.delete(name);
  if (kind && url.searchParams.get("layout") === "stages") url.searchParams.set("kind", kind);
  if (itemId) url.searchParams.set("item", itemId);
  else url.searchParams.delete("item");
  return url.href;
}

function Pill({ tone = "", children }) {
  return <span className={"delivery-pill " + tone}>{children}</span>;
}

export function ItemSummary({ card, board, evidence, environment, recipient, openEnvironments }) {
  const stage = board.flows[card.kind].states.find(s => s.id === card.stateId)?.label;
  const { delivered, partial, deployable, awaiting_observation: waiting, deployed,
    partial_deployment: partlyDeployed, last_observation: last } = evidence;
  return <section aria-label="待辦交付狀態" className="delivery-summary">
    <div className="bar">
      <div className="row"><Pill tone="indigo">{card.kind}</Pill><h2>{card.title}</h2>
        {card.createdLabel && <small>{card.createdLabel}</small>}</div>
      <a href={backlogHref(card.id, card.kind)}><Icon name="back" size={15}/> 返回需求</a>
    </div>
    <dl>
      <div><dt>工作階段</dt><dd>{stage || card.stateId}</dd></div>
      <div><dt>{recipient ? "交付給" + recipient : "交付狀態"}</dt>
        <dd>{delivered ? "整項已交付" : partial ? "部分成果已交付" : "尚無已交付成果"}</dd></div>
      <div><dt>部署狀態{environment && " · " + environment.displayName}</dt>
        <dd>{!deployable ? "部署不適用" : !environment ? "尚未設定環境" : waiting ? "待核對實際版本" :
          deployed ? "已部署" : partlyDeployed ? "部分成果已部署" : "尚無確認部署證據"}</dd>
        {deployable && last && <small>{waiting ? "最後確認" : "環境版本"} · {last.artifact} · <Time value={last.occurred_at}/></small>}
        {deployable && openEnvironments && <button className="delivery-link" onClick={openEnvironments}>
          查看環境 <Icon name="go" size={15}/></button>}
      </div>
    </dl>
  </section>;
}

function ClosureReminders({ model, items, flows, handoffs, attempts }) {
  const reminders = closureReminders(model, items, handoffs, attempts);
  if (!reminders.size) return null;
  const names = new Map(model.environments.map(e => [e.environment_id, e.displayName]));
  return <section role="status" aria-label="未關單提醒" className="delivery-review">
    <h3><Icon name="clock" size={17}/> 有 {reminders.size} 張需求單尚未關閉</h3>
    <p>以下需求已整項交付，並在列出的環境核對過版本。請確認是否可以關單。</p>
    <ul>{Array.from(reminders.values(), ({ item, checks }) => {
      const stage = flows[item.kind].states.find(s => s.id === item.stateId);
      return <li key={item.id}>
        <div>
          <strong>{item.kind} · {item.displayName}</strong>
          <Pill tone="warn">{stage?.label || item.stateId}</Pill>
          <small>{Array.from(checks.values(), check =>
            (names.get(check.environment_id) || check.environment_name) + " · " + check.artifact).join("、")}</small>
        </div>
        <a href={backlogHref(item.id, item.kind)} aria-label={"查看需求 · " + item.displayName}>
          查看需求 <Icon name="go" size={15}/>
        </a>
      </li>;
    })}</ul>
  </section>;
}

function Scope({ rows, items, current }) {
  return <ul className="delivery-contents">{rows.map(row => {
    const item = items.find(i => i.id === row.item_id);
    return <li key={row.item_id}>
      <Pill tone={!row.included ? "warn" : row.coverage === "full" ? "" : "indigo"}>
        {!row.included ? "延期" : row.coverage === "full" ? "整項" : "部分"}</Pill>
      <div><strong>{row.title}</strong>{current === row.item_id && <small> · 目前需求</small>}
        {item?.createdLabel && <small> · {item.createdLabel}</small>}
        <p>{row.outcome}</p></div>
    </li>;
  })}</ul>;
}

function Empty({ icon, title, children }) {
  return <div className="delivery-empty">
    <span><Icon name={icon} size={26}/></span>
    <div><h2>{title}</h2>{children}</div>
  </div>;
}

const newest = (a, b) => b.occurred_at.localeCompare(a.occurred_at) ||
  (b.recorded_at || "").localeCompare(a.recorded_at || "");
const attemptLabel = a => a.mode === "rollback" ? "回復" : a.mode === "retry" ?
  (a.effect === "restore" ? "重試回復" : "重試") : "部署";
const resultLabel = a => a.result === "succeeded" ? "成功" : "失敗";

// Follow explicit references only. Multiple deliveries can use the same artifact.
function groupByHandoff(attempts) {
  const origin = new Map(), groups = new Map();
  for (const attempt of attempts) {
    const id = attempt.handoff_id || origin.get(attempt.previous_id);
    if (!id) continue;
    origin.set(attempt.attempt_id, id);
    if (!groups.has(id)) groups.set(id, []);
    groups.get(id).push(attempt);
  }
  return groups;
}

function LinkedAttempts({ attempts, environments, showEnvironment }) {
  if (!attempts?.length) return null;
  const byEnvironment = Map.groupBy(attempts.toSorted(newest), a => a.environment_id);
  return <div className="delivery-related">
    <small>相關部署</small>
    {Array.from(byEnvironment, ([id, rows]) => {
      const latest = rows.find(a => a.handoff_id);
      const restore = rows[0].effect === "restore" ? rows[0] : null;
      return <button key={id} onClick={() => showEnvironment(id, restore || latest)}>
        {environments.find(env => env.environment_id === id)?.displayName || latest.environment_name} · {latest.artifact} · {attemptLabel(latest)}{resultLabel(latest)}
        {restore && <> · 後續{attemptLabel(restore)}至 {restore.artifact}（{resultLabel(restore)}）</>}
        <Icon name="go" size={14}/></button>;
    })}
  </div>;
}

function HandoffCard({ handoff, model, items, itemId, edit, attempts, showEnvironment }) {
  const draft = handoff.status === "draft";
  const policy = handoff.policy || handoff.draft_policy;
  const environment = model.environments.find(e => e.environment_id === policy.primary_environment_id);
  const deployable = handoff.scope.some(row => row.included && model.applicability[row.item_id] !== false);
  return <article className="delivery-entry">
    <div className="bar">
      <div>
        <div className="row"><Pill tone={draft ? "indigo" : "ok"}>{draft ? "草案" : "已交付"}</Pill>
          <h3>{handoff.recipient || "尚未指定對象"}</h3>
          <span className="delivery-version"><Icon name="cube" size={15}/> {handoff.artifact || "待補版本"}</span></div>
        <small>{draft ? "建立於 " : "交付於 "}<Time value={handoff.occurred_at || handoff.created_at}/></small>
      </div>
      {edit && <div className="row">
        {handoff.artifact && deployable && <button onClick={() => edit("attempt", { handoff })}>記錄部署</button>}
        {draft && <button className="primary" onClick={() => edit("record", { handoff })}>確認交付</button>}
      </div>}
    </div>
    <Scope rows={handoff.scope} items={items} current={itemId}/>
    {!draft && <p className="delivery-proof"><Icon name="note" size={16}/> {handoff.evidence_kind} · {handoff.evidence}</p>}
    {draft && edit && <p>對方收到成果後，請用「確認交付」補上{!handoff.artifact && "版本與"}交付證據。</p>}
    <LinkedAttempts attempts={attempts} environments={model.environments} showEnvironment={showEnvironment}/>
    <details><summary>當時的設定與需求版本</summary>
      <p>{policy.recipient || "逐次指定對象"} · {policy.evidence_kind} · {environment ? "主要環境 " + environment.displayName : "未指定主要環境"}</p>
      {handoff.scope.map(row => <p key={row.item_id}>{row.title} · {row.source_version}</p>)}
    </details>
  </article>;
}

export function Handoffs({ model, items, itemId, flows, evidence, filters, edit, showEnvironment }) {
  const recipients = new Set([filters.recipient, model.policy.recipient, ...model.handoffs.map(h => h.recipient)].filter(Boolean));
  const handoffs = itemId ? evidence.handoffs : model.handoffs.filter(h => !filters.recipient || h.recipient === filters.recipient);
  const drafts = handoffs.filter(h => h.status === "draft").sort((a,b) => b.created_at.localeCompare(a.created_at));
  const recorded = handoffs.filter(h => h.status === "recorded").sort(newest);
  const linked = groupByHandoff(model.attempts);
  if (!items.length) return <Empty icon="tree" title="還沒有可交付的需求">
    <p>先到需求看板建立需求，再選擇這次要交付的成果。</p>
    <a className="action-link" href={backlogHref()}>前往需求看板 <Icon name="go" size={16}/></a>
  </Empty>;
  const add = edit && <button className="primary" onClick={() => edit("draft", { recipient: filters.recipient })}>
    <Icon name="plus" size={16}/>新增交付</button>;
  return <section className="delivery-pane" aria-label="交付清單">
    {(handoffs.length > 0 || filters.recipient) && <div className="bar">
      <div className="row">
        <h2>草案 {drafts.length} · 已交付 {recorded.length}</h2>
        <select aria-label="篩選交付對象" value={filters.recipient} onChange={e => filters.onRecipient(e.target.value)}>
          <option value="">全部交付對象</option>{Array.from(recipients, r => <option key={r}>{r}</option>)}</select>
      </div>{add}
    </div>}
    {!handoffs.length && (filters.recipient ?
      <Empty icon="search" title="沒有這個對象的交付紀錄"><button onClick={() => filters.onRecipient("")}>清除對象篩選</button></Empty> :
      <Empty icon="cube" title={itemId ? "這項需求還沒有交付紀錄" : "還沒有交付紀錄"}>
        {edit && <><p>先選這次要交給誰、包含哪些成果。還沒完成的部分可以標記延期，收到簽收證據後再確認交付。</p>
          {add}</>}
      </Empty>)}
    <ClosureReminders model={model} items={items} flows={flows} handoffs={handoffs}/>
    {[...drafts, ...recorded].map(h => <HandoffCard key={h.handoff_id} handoff={h} model={model} items={items}
      itemId={itemId} edit={edit} attempts={linked.get(h.handoff_id)} showEnvironment={showEnvironment}/>)}
  </section>;
}

function EnvironmentTile({ env, selected, model, choose }) {
  const here = row => row.environment_id === env.environment_id;
  const last = model.observations.filter(here).sort(newest)[0];
  const attempt = model.attempts.filter(here).sort(newest)[0];
  const waiting = awaitingCheck(attempt, last);
  return <button className="delivery-tile" aria-pressed={selected} onClick={() => choose(env.environment_id)}>
    <span className="bar"><strong>{env.displayName}</strong>
      {env.retired ? <Pill>已停用</Pill> : waiting ? <Pill tone="warn">待核對</Pill> :
        last ? <Pill tone="ok">已核對</Pill> : <Pill>尚未核對</Pill>}</span>
    <span>{waiting ? "目前版本未知" : last ? last.artifact : "尚無版本紀錄"}</span>
    <small>{last ? <>{waiting && "最後確認 " + last.artifact + " · "}<Time value={last.occurred_at}/></> :
      env.purpose || "尚未記錄環境查核"}</small>
  </button>;
}

function Deployment({ attempt, model, items, itemId, edit, targeted }) {
  const entry = useRef(null);
  useEffect(() => {
    if (targeted) entry.current?.focus();
  }, [targeted]);
  const success = attempt.result === "succeeded";
  const previous = model.attempts.find(a => a.attempt_id === attempt.previous_id);
  const source = model.handoffs.find(h => h.handoff_id === attempt.handoff_id);
  const canRetry = attempt.scope.every(row => !row.included || model.applicability[row.item_id] !== false);
  return <article className="delivery-event" ref={entry} tabIndex={-1}>
    <div className="bar">
      <div className="row"><Pill tone={success ? "ok" : "bad"}>{attemptLabel(attempt)}{resultLabel(attempt)}</Pill>
        <h3>{attempt.artifact}</h3><small><Time value={attempt.occurred_at}/></small></div>
      {edit && (success || canRetry) && <button onClick={() => edit("attempt", { attempt, mode: success ? "rollback" : "retry" })}>
        {success ? "記錄回復" : "記錄重試"}</button>}
    </div>
    <p>{attempt.evidence}</p>
    {source && <small>來自{source.status === "draft" ? "草案" : "交付"} · {source.recipient || "未指定對象"} · <Time value={source.occurred_at || source.created_at}/></small>}
    {previous && <small>前次{attemptLabel(previous)} · {previous.artifact} · <Time value={previous.occurred_at}/></small>}
    <details open={targeted || undefined}><summary>{attempt.effect === "restore" ? "受影響的需求" : "部署範圍"} · {attempt.scope.length}</summary>
      <Scope rows={attempt.scope} items={items} current={itemId}/>
    </details>
  </article>;
}

export function Environments({ model, environment, choose, items, itemId, flows, evidence, edit, targetAttempt }) {
  if (!model.environments.length) return <Empty icon="layers" title="還沒有部署環境">
    <p>為 QA、客戶驗收或正式環境分別記錄部署結果，再核對每個環境實際使用的版本。交付可以獨立記錄。</p>
    {edit && <button className="primary" onClick={() => edit("environment")}><Icon name="plus" size={16}/>新增環境</button>}
  </Empty>;
  const here = row => row.environment_id === environment?.environment_id;
  const attempts = model.attempts.filter(here).sort(newest);
  const related = new Set(evidence?.attempts.map(a => a.attempt_id));
  const visible = itemId ? attempts.filter(a => related.has(a.attempt_id) || a.attempt_id === targetAttempt) : attempts;
  const observations = model.observations.filter(here).sort(newest);
  const pending = awaitingCheck(attempts[0], observations[0]);
  const applicable = itemId ? evidence.deployable : items.some(i => model.applicability[i.id] !== false);
  const context = { environmentId: environment?.environment_id };
  return <section className="delivery-pane" aria-label="環境部署">
    <ClosureReminders model={model} items={items} flows={flows} attempts={visible}/>
    <div className="delivery-tiles">{model.environments.map(env =>
      <EnvironmentTile key={env.environment_id} env={env} model={model}
        selected={env === environment} choose={choose}/>)}</div>
    {!environment ? <p role="alert">找不到指定的環境，請重新選擇。</p> : <>
      <div className="bar">
        <div><h2>{environment.displayName} · 部署與查核</h2>
          <p>{itemId && targetAttempt && !related.has(targetAttempt) ? "額外顯示從交付卡選取的部署紀錄，請展開範圍查看相關需求。" :
            itemId ? "顯示這項需求及子項的部署，以及整個環境的版本查核。" : "依實際發生時間排序，最新紀錄在上方。"}</p></div>
        {edit && <div className="row">
          {!environment.retired && applicable && <button className={pending ? "" : "primary"}
            onClick={() => edit("attempt", context)}><Icon name="plus" size={16}/>記錄部署</button>}
          <button className={pending ? "primary" : ""} onClick={() => edit("observe", { ...context, attempt: attempts[0] })}>
            <Icon name="check" size={16}/>核對版本</button>
        </div>}
      </div>
      {pending && <p className="delivery-warning">最近一次{attemptLabel(attempts[0])} {attempts[0].artifact} {resultLabel(attempts[0])}，尚未核對環境中的實際版本。</p>}
      {!visible.length && !observations.length && <p className="empty">目前沒有符合的部署或查核紀錄。</p>}
      <div className="delivery-events">
        {[...visible, ...observations].sort(newest).map(row => row.attempt_id ?
          <Deployment targeted={targetAttempt === row.attempt_id} key={"a-" + row.attempt_id} attempt={row} model={model} items={items}
            itemId={itemId} edit={!environment.retired && edit}/> :
          <article key={"o-" + row.observation_id} className="delivery-event">
            <div className="row"><Pill tone="indigo">環境查核</Pill><h3>{row.artifact}</h3><small><Time value={row.occurred_at}/></small></div>
            <p>{row.evidence}</p>
          </article>)}
      </div>
    </>}
  </section>;
}

export function DeliverySettings({ model, items, itemId, edit }) {
  const primary = model.environments.find(e => e.environment_id === model.policy.primary_environment_id);
  const exempt = items.filter(i => model.applicability[i.id] === false);
  return <section className="delivery-pane" aria-label="交付設定">
    <div className="delivery-entry">
      <div className="bar"><h2>產品交付設定</h2>
        {edit && <button onClick={() => edit("policy")}>編輯交付設定</button>}</div>
      <dl>
        <div><dt>交付對象</dt><dd>{model.policy.recipient || "每次交付時指定"}</dd></div>
        <div><dt>必要證據類別</dt><dd>{model.policy.evidence_kind}</dd></div>
        <div><dt>主要環境</dt><dd>{primary?.displayName || "未指定"}</dd></div>
      </dl>
    </div>
    <div className="delivery-entry">
      <div className="bar"><h2>部署環境</h2>
        {edit && <button onClick={() => edit("environment")}><Icon name="plus" size={15}/>新增環境</button>}</div>
      {!model.environments.length && <p>有部署需求時再新增環境。</p>}
      {model.environments.map(env => <div className="bar delivery-env-row" key={env.environment_id}>
        <div className="row"><strong>{env.displayName}</strong>
          {env === primary && <Pill tone="indigo">主要環境</Pill>}{env.retired && <Pill>已停用</Pill>}{env.name === env.displayName && <span>{env.purpose}</span>}</div>
        {edit && <button onClick={() => edit("environment", { environmentId: env.environment_id })}>編輯環境</button>}
      </div>)}
    </div>
    <div className="delivery-entry">
      <div className="bar"><h2>需要部署的需求</h2>
        {edit && items.length > 0 && <button onClick={() => edit("applicability")}>編輯部署設定</button>}</div>
      <p>預設所有需求都需要部署。文件、研究成果等可以單獨標示為不需要部署。</p>
      {itemId && <strong>目前需求 · {model.applicability[itemId] === false ? "不需要部署" : "需要部署"}</strong>}
      {exempt.length > 0 && <p>不需要部署 · {exempt.map(i => i.displayName).join("、")}</p>}
    </div>
  </section>;
}
