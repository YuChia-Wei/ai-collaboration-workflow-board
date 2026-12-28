import React, { useState } from "react";
import { Dialog, Icon } from "../ui.jsx";

const days = [
  "星期一",
  "星期二",
  "星期三",
  "星期四",
  "星期五",
  "星期六",
  "星期日",
];

// Sprint dates are calendar days. Use the local date for today and UTC for
// date-only arithmetic so time zone changes cannot move a period by a day.
function today() {
  const now = new Date();
  return new Date(now.getTime() - now.getTimezoneOffset() * 60000).toISOString().slice(0, 10);
}

function addDays(date, count) {
  if (!date || date.length !== 10) return "";
  const result = new Date(date + "T00:00:00Z");
  result.setUTCDate(result.getUTCDate() + count);
  return result.getUTCFullYear() <= 9999 ? result.toISOString().slice(0, 10) : "";
}

function weekday(date) {
  return new Date(date + "T00:00:00Z").getUTCDay() || 7;
}

function alignedStart(date, day) {
  return addDays(date, (day - weekday(date) + 7) % 7);
}

function nextStart(sprints, day, earliest = today()) {
  if (!earliest) return "";
  const last = sprints.at(-1);
  const from = last && last.endDate >= earliest ? addDays(last.endDate, 1) : earliest;
  return alignedStart(from, day);
}

function duration(sprint) {
  return (Date.parse(sprint.endDate) - Date.parse(sprint.startDate) + 86400000) / 604800000;
}

// Keep a numeric suffix (including zero padding) when there is one.
function advanceName(name, offset) {
  if (!offset) return name;
  const suffix = name.match(/(\d+)$/)?.[1];
  if (!suffix) return name + " " + (offset + 1);
  return name.slice(0, -suffix.length) + (BigInt(suffix) + BigInt(offset)).toString().padStart(suffix.length, "0");
}

function usePeriod(date, weekdayNumber, durationWeeks) {
  const [draft, setDraft] = useState(null);
  const { anchor, day, weeks } = draft ?? { anchor: date, day: weekdayNumber, weeks: durationWeeks };
  const start = alignedStart(anchor, day);
  return {
    day, weeks, start,
    set(anchor, day, weeks) { setDraft({ anchor, day, weeks }); },
    fields: { durationWeeks: weeks, startWeekday: day, startDate: start },
    period(index) {
      return { start: addDays(start, index * weeks * 7), end: addDays(start, (index + 1) * weeks * 7 - 1) };
    },
  };
}

function PeriodFields({ period, onChange, fallback }) {
  function update(date, day, weeks) {
    period.set(date, day, weeks);
    onChange?.(day, weeks);
  }
  return <div className="sprint-fields">
    <label>開始日期
      <input required type="date" name="date" max="9999-12-31" value={period.start}
        onChange={e => {
          const date = e.target.value;
          update(date, date ? weekday(date) : period.day, period.weeks);
        }}/>
    </label>
    <label>起始星期
      <select name="day" value={period.day} onChange={e => {
        const day = Number(e.target.value);
        update(period.start || fallback, day, period.weeks);
      }}>
        {days.map((d, i) => <option value={i + 1} key={d}>{d}</option>)}
      </select>
    </label>
    <label>週數
      <select name="weeks" value={period.weeks} onChange={e => update(period.start, period.day, Number(e.target.value))}>
        {[1, 2, 3, 4].map(n => <option key={n} value={n}>{n} 週</option>)}
      </select>
    </label>
  </div>;
}

function Dates({ rows }) {
  return <ol className="sprint-dates" aria-label="日期預覽">
    {rows.map(({name, start, end, original}, i) => <li key={i}>
      <strong>{name}</strong>
      <div>
        {original && (start !== original.startDate || end !== original.endDate) &&
          <del>{original.startDate} — {original.endDate}</del>}
        <span>{start} — {end}</span>
      </div>
    </li>)}
  </ol>;
}

const invalidDate = "請選擇有效日期，結束日不可超過 9999 年。";

function CreateSprints({ board, run, saved }) {
  const { calendarRevision, sprintSettings: cadence, sprints } = board;
  const [name, setName] = useState("");
  const [count, setCount] = useState("1");
  const [defaultForRevision, setDefaultForRevision] = useState(null);
  const amount = Number(count);
  const validCount = Number.isInteger(amount) && amount >= 1 && amount <= 52;
  const last = sprints.at(-1);
  const suggestedName = last ? advanceName(last.name, 1) : "Sprint 01";
  const period = usePeriod(nextStart(sprints, cadence.startWeekday, saved ? addDays(saved.endDate, 1) : today()),
    cadence.startWeekday, cadence.durationWeeks);
  const { day, weeks, start } = period;
  const changed = weeks !== cadence.durationWeeks || day !== cadence.startWeekday;
  const saveAsDefault = changed && defaultForRevision === calendarRevision;
  const nextDay = saveAsDefault ? day : cadence.startWeekday;
  const nextWeeks = saveAsDefault ? weeks : cadence.durationWeeks;
  const firstName = name.trim() || (amount > 1 ? suggestedName : "");
  const rows = Array.from({ length: validCount ? amount : 1 }, (_, index) =>
    ({ name: advanceName(firstName, index), ...period.period(index) }));
  const end = rows.at(-1).end;
  const overlap = end && sprints.find(s => s.startDate <= end && s.endDate >= start);
  const suggestedStart = !overlap && nextStart(sprints, nextDay, addDays(end, 1));
  const issue = !validCount ? "一次可建立 1 至 52 期。" : !end ? invalidDate :
    overlap ? "與「" + overlap.name + "」重疊，請改選其他日期。" :
    rows.some(r => r.name.length > 160) ? "自動編號後的名稱超過 160 字，請縮短名稱。" : "";

  function create(event) {
    event.preventDefault();
    if (issue || !firstName) return;
    const data = { sprintId: crypto.randomUUID(), name: firstName, ...period.fields, saveAsDefault };
    if (amount > 1)
      data.following = rows.slice(1).map(row => ({ sprintId: crypto.randomUUID(), name: row.name }));
    run("createSprint", data);
  }

  function continueLast() {
    const date = addDays(last.endDate, 1);
    period.set(date, weekday(last.startDate), duration(last));
    setDefaultForRevision(null);
    if (!name.trim()) setName(suggestedName);
  }

  return <form className="sprint-settings" aria-labelledby="create-sprint" onSubmit={create}>
    <div className="sprint-form-heading">
      <h2 id="create-sprint">建立 Sprint</h2>
      {last && <button type="button" className="item-link" onClick={continueLast}>
        <Icon name="calendar" size={16}/>接續上一期
      </button>}
    </div>
    <div className="sprint-names">
      <label>Sprint 名稱
        <input name="name" maxLength={160} value={name} required={amount === 1}
          placeholder={suggestedName} onChange={e => setName(e.target.value)}/>
      </label>
      <label>建立期數
        <input name="count" type="number" required min="1" max="52" value={count} onChange={e => setCount(e.target.value)}/>
      </label>
    </div>
    <p className="sprint-next">建立多期時，名稱末尾的編號會自動遞增。</p>
    <fieldset aria-describedby="sprint-preview">
      <legend>規劃週期</legend>
      <PeriodFields period={period} fallback={nextStart(sprints, day)} onChange={(d, w) => {
        if (d === cadence.startWeekday && w === cadence.durationWeeks) setDefaultForRevision(null);
      }}/>
      <div id="sprint-preview" className="sprint-preview" aria-live="polite">
        {end && validCount && <p>{amount > 1 && "共 " + amount + " 期 · "}<time dateTime={start}>{start}（{days[day - 1]}）</time>至 <time dateTime={end}>{end}（{days[weekday(end) - 1]}）</time></p>}
        {issue && <p className="sprint-warning">{issue}</p>}
      </div>
      {amount > 1 && validCount && end && <Dates rows={rows}/>}
      {changed && <label className="sprint-default">
        <input type="checkbox" name="saveAsDefault" checked={saveAsDefault}
          aria-describedby="sprint-next" onChange={e => setDefaultForRevision(e.target.checked ? calendarRevision : null)}/>
        將週數與起始星期設為產品預設
      </label>}
      <p id="sprint-next" className="sprint-next" aria-live="polite">
        {changed && (saveAsDefault ? "已排定的日期不變。" : amount > 1 ? "只套用於本次建立的期間。" : "這次調整只套用於本期。")}
        下一期預設為 {nextWeeks} 週，{days[nextDay - 1]}開始。
        {suggestedStart && <>建議開始日為 <time dateTime={suggestedStart}>{suggestedStart}</time>。</>}
      </p>
    </fieldset>
    <button className="primary" disabled={!!issue || !firstName}>
      {validCount && amount > 1 ? "建立 " + amount + " 期 Sprint" : "建立 Sprint"}
    </button>
  </form>;
}

export function EditPeriodDialog({ board, sprintId, run, feedback, onCancel, blocked }) {
  const { sprints, calendarRevision } = board;
  const index = sprints.findIndex(s => s.id === sprintId);
  const selected = sprints[index];
  const period = usePeriod(selected.startDate, weekday(selected.startDate), duration(selected));
  const [confirmedRevision, setConfirmedRevision] = useState(null);
  const includeFollowing = confirmedRevision === calendarRevision;
  const rows = sprints.slice(index, includeFollowing ? undefined : index + 1)
    .map((sprint, n) => ({ name: sprint.name, ...period.period(n), original: sprint }));
  const end = rows.at(-1).end;
  const previous = sprints[index - 1], next = sprints[index + 1];
  const issue = !end ? invalidDate :
    previous && period.start <= previous.endDate ? "開始日須晚於「" + previous.name + "」的結束日 " + previous.endDate + "。" :
    !includeFollowing && next && end >= next.startDate ? "本期須在「" + next.name + "」之前結束。若要一起順延，請選「本期及之後」。" : "";
  const unchanged = rows.every(r => r.start === r.original.startDate && r.end === r.original.endDate) &&
    (!includeFollowing || (period.day === board.sprintSettings.startWeekday && period.weeks === board.sprintSettings.durationWeeks));

  return <Dialog title="調整 Sprint 週期" locked={blocked} onDismiss={onCancel}>
    {feedback}
    <form className="edit-period" onSubmit={e => {
      e.preventDefault();
      if (!unchanged && !issue) run("rescheduleSprint", { sprintId, ...period.fields, includeFollowing });
    }}>
      <fieldset disabled={blocked}>
        <strong>{selected.name}</strong>
        <PeriodFields period={period} fallback={selected.startDate}/>
        <fieldset className="scope-options">
          <legend>套用範圍</legend>
          <label><input type="radio" name="scope" checked={!includeFollowing}
            onChange={() => setConfirmedRevision(null)}/>只改本期</label>
          <label><input type="radio" name="scope" checked={includeFollowing}
            onChange={() => setConfirmedRevision(calendarRevision)}/>本期及之後</label>
        </fieldset>
        <p className="sprint-next">{includeFollowing
          ? "從本期起連續重排 " + rows.length + " 期，原有空檔會消失，並更新往後建立的預設週期。"
          : "其他期的日期和產品預設維持不變。"} 已排入的需求會留在原來的 Sprint。</p>
        {issue && <p role="alert">{issue}</p>}
        {end && <Dates rows={rows}/>}
        <div className="board-actions">
          <button type="button" onClick={onCancel}>取消</button>
          <button className="primary" disabled={!!issue || unchanged}>
            {includeFollowing ? "更新 " + rows.length + " 期及預設" : "儲存本期"}
          </button>
        </div>
      </fieldset>
    </form>
  </Dialog>;
}

function SprintItems({ sprint, items, open, schedule, adjust, updated }) {
  const name = sprint?.name ?? "未排期";
  return <section aria-label={name} className="sprint-group">
    <div className="sprint-heading">
      <h3>{name}</h3>
      {sprint && <span>{sprint.startDate} — {sprint.endDate}</span>}
      <span>{items.length} 項待辦</span>
      {adjust && sprint && <button aria-label={"調整週期 · " + name} className="item-link"
        onClick={() => adjust(sprint.id)}><Icon name="calendar" size={15}/>調整週期</button>}
    </div>
    {updated && <p role="status">{updated.includeFollowing ? "已調整本期及後續排程，並更新預設週期。" : "已調整本期，其他排程維持不變。"}</p>}
    {items.map(item => (
      <div className="sprint-row" key={item.id}>
        <span className="kind" data-kind={item.kind}>{item.kind}</span>
        <button className="item-link" onClick={() => open(item)}>{item.displayName}</button>
        {schedule && <button aria-label={"調整排期 · " + item.displayName}
          onClick={() => schedule(item)}>調整排期</button>}
      </div>
    ))}
  </section>;
}

export function Sprints({ board, run, canPlan, open, schedule, created, adjust }) {
  const { sprintSettings: cadence, sprints, items } = board;
  const saved = !created?.changed && sprints.find(s => s.id === created?.sprintId);
  const groups = Map.groupBy(items, i => i.sprintId ?? null);
  const assign = canPlan && sprints.length > 0 ? schedule : null;
  return <>
    <div className="sprint-heading">
      <h2>Sprint 行事曆</h2>
      {saved && <span role="status">已建立{created.following?.length ? " " + (created.following.length + 1) + " 期 Sprint" : "「" + saved.name + "」"}{created.saveAsDefault ? "，並更新產品預設。" : "，產品預設維持不變。"}</span>}
      {!canPlan && <span>每 {cadence.durationWeeks} 週一個 Sprint，從{days[cadence.startWeekday - 1]}開始。</span>}
    </div>
    {!sprints.length && <p className="empty">尚未規劃 Sprint。</p>}
    {canPlan && <CreateSprints board={board} run={run} saved={saved}/>}
    <SprintItems items={groups.get(null) || []} open={open} schedule={assign}/>
    {sprints.map(sprint => <SprintItems key={sprint.id} sprint={sprint}
      items={groups.get(sprint.id) || []} open={open} schedule={assign} adjust={canPlan && adjust}
      updated={created?.changed && created.sprintId === sprint.id && created}/>)}
  </>;
}
