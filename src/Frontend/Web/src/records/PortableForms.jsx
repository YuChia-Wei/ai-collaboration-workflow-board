import React, { useState } from 'react';
import { LOCAL_TRANSITIONS } from './recordModels.js';
import { S } from './recordStyles.js';

function Field({ id, label, initial = '', ...props }) {
  return <label style={{ ...S.label, flex: '1 1 170px' }} htmlFor={id}>
    {label}
    <input style={S.input} id={id} name={id} defaultValue={initial} required {...props}/>
  </label>;
}

function StateOptions({ id, status, label }) {
  return <label style={S.label} htmlFor={id}>
    {label}
    <select id={id} name={id} style={S.input} defaultValue="">
      <option value="">維持 {status}</option>
      {(LOCAL_TRANSITIONS[status] || []).map(next => <option key={next}>{next}</option>)}
    </select>
  </label>;
}

function fields(event) {
  event.preventDefault();
  const entries = new FormData(event.currentTarget);
  return name => String(entries.get(name) || '').trim();
}

export function PortableCreate({ submit, edit, disabled }) {
  function create(event) {
    const value = fields(event);
    const id = value('wr-cw-id');
    const payload = {
      title: value('wr-cw-title'), goal: value('wr-cw-goal'),
      authorized_scope: value('wr-cw-scope'),
      source: { repo: value('wr-cw-repo'), branch: value('wr-cw-branch'), commit: value('wr-cw-commit') },
      policy_version: value('wr-cw-policy'), template_version: value('wr-cw-template'),
      next_step: value('wr-cw-next'), next_owner: value('wr-cw-nextowner'),
    };
    if (event.nativeEvent.submitter?.value === 'edit') edit('create_workflow', payload, id, 0);
    else submit('create_workflow', payload, id, 0);
  }
  return <form style={S.col} onSubmit={create}>
    <div style={S.row}>
      <Field id="wr-cw-id" label="工作 ID"/>
      <Field id="wr-cw-title" label="標題"/>
      <Field id="wr-cw-goal" label="目標"/>
      <Field id="wr-cw-scope" label="授權範圍"/>
    </div>
    <div style={S.row}>
      <Field id="wr-cw-repo" label="來源儲存庫"/>
      <Field id="wr-cw-branch" label="分支"/>
      <Field id="wr-cw-commit" label="來源提交"/>
      <Field id="wr-cw-policy" label="政策版本"/>
      <Field id="wr-cw-template" label="範本版本"/>
    </div>
    <div style={S.row}>
      <Field id="wr-cw-next" label="下一步"/>
      <Field id="wr-cw-nextowner" label="下一步負責人"/>
    </div>
    <div style={S.row}>
      <button type="submit" style={S.btnPrimary} disabled={disabled}>提交建立工作流</button>
      <button type="submit" style={S.btn} value="edit" formNoValidate>帶入進階編輯器</button>
    </div>
  </form>;
}

export function PortableUpdate({ workflow, submit, edit, disabled }) {
  function update(event) {
    const value = fields(event);
    const payload = { next_step: value('wr-up-next'), next_owner: value('wr-up-nextowner') };
    if (value('wr-up-status')) payload.status = value('wr-up-status');
    if (event.nativeEvent.submitter?.value === 'edit') edit('update_workflow', payload);
    else submit('update_workflow', payload);
  }
  return <form style={{ ...S.subCard, ...S.col }} onSubmit={update}>
    <strong>更新本機工作紀錄</strong>
    <div style={S.row}>
      <StateOptions id="wr-up-status" status={workflow.status} label="工作狀態"/>
      <Field id="wr-up-next" label="下一步" initial={workflow.next_step}/>
      <Field id="wr-up-nextowner" label="下一步負責人" initial={workflow.next_owner}/>
    </div>
    <div style={S.row}>
      <button type="submit" style={S.btnPrimary} disabled={disabled}>儲存中繼資料</button>
      <button type="submit" style={S.btn} value="edit">帶入進階編輯器</button>
    </div>
  </form>;
}

export function PortableSteps({ tasks, evidences, submit, disabled }) {
  const [selected, setSelected] = useState('');
  const step = tasks.find(t => t.id === selected);
  function add(event) {
    const value = fields(event);
    submit('add_step', {
      id: value('wr-task-id'), title: value('wr-task-title'),
      owner_skill: value('wr-task-owner'), order: Number(value('wr-task-order')),
    });
  }
  function transition(event) {
    const value = fields(event);
    const payload = { id: selected, result: value('wr-tr-summary'),
      evidence_ids: new FormData(event.currentTarget).getAll('evidence') };
    if (value('wr-tr-status')) payload.status = value('wr-tr-status');
    submit('update_step', payload);
  }
  return <>
    <form style={{ ...S.subCard, ...S.col }} onSubmit={add}>
      <strong>新增步驟</strong>
      <div style={S.row}>
        <Field id="wr-task-id" label="步驟 ID"/>
        <Field id="wr-task-title" label="步驟名稱"/>
        <Field id="wr-task-owner" label="負責技能"/>
        <Field id="wr-task-order" label="順序" type="number" min={0} initial={tasks.length + 1}/>
      </div>
      <div><button type="submit" style={S.btnPrimary} disabled={disabled}>提交新增步驟</button></div>
    </form>
    {tasks.length > 0 && <form style={{ ...S.subCard, ...S.col }} onSubmit={transition}>
      <strong>更新步驟</strong>
      <label htmlFor="wr-tr-task" style={S.label}>目標步驟
        <select id="wr-tr-task" style={S.input} value={selected} onChange={e => setSelected(e.target.value)} required>
          <option value="">選擇步驟</option>
          {tasks.map(task => <option key={task.id} value={task.id}>{task.id} · {task.title}</option>)}
        </select>
      </label>
      {step && <div style={S.col} key={step.id}>
        <StateOptions id="wr-tr-status" status={step.status} label="步驟狀態"/>
        <Field id="wr-tr-summary" label="步驟結果" initial={step.result ?? ''} required={false}/>
        <p style={S.muted}>完成步驟時請填寫結果，並選擇至少一筆證據。</p>
        {evidences.map(ev => <label key={ev.id}>
          <input type="checkbox" name="evidence" value={ev.id} defaultChecked={step.evidence_ids.includes(ev.id)}/>
          {ev.id} · {ev.result}
        </label>)}
        <div><button type="submit" style={S.btnPrimary} disabled={disabled}>更新步驟狀態</button></div>
      </div>}
    </form>}
  </>;
}
