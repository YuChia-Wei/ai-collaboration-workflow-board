import React from "react";
import { Icon } from "../ui.jsx";

export function ItemChoice({ items, ...props }) {
  return <label>需求<select aria-label="需求" required {...props}>
    <option value="">選擇需求</option>
    {items.map(item => <option key={item.id} value={item.id}>{item.kind} · {item.displayName}</option>)}
  </select></label>;
}

function newRow(itemId = "") {
  return { item_id: itemId, coverage: "partial", included: true, outcome: "" };
}

export function initialScope(items, itemId, source) {
  if (!source) return [newRow(items.find(item => item.id === itemId)?.id)];
  return source.map(({ item_id, included, coverage, outcome }) => ({ item_id, included, coverage, outcome }));
}

const coverageName = row => !row.included ? "延期" : row.coverage === "full" ? "整項" : "部分";

export function ScopeSummary({ scope, title }) {
  return <section className="de-summary">
    <h3>{title}</h3>
    {scope.map(row => <div key={row.item_id}>
      <span>{coverageName(row)}</span>
      <p><strong>{row.title}</strong> · {row.outcome}</p>
    </div>)}
  </section>;
}

export function ScopeEditor({ items, rows, setRows, source, restoring }) {
  function change(index, patch) {
    setRows(rows.map((row, i) => index === i ? { ...row, ...patch } : row));
  }
  function changeCoverage(index, value) {
    const row = rows[index];
    const included = value !== "deferred";
    const coverage = value === "full" ? "full" : "partial";
    // Keep the original outcome when switching between an included result and a reason for deferral.
    const swap = row.included === included ? {} : { outcome: row.alternate ?? "", alternate: row.outcome };
    change(index, { included, coverage, ...swap });
  }
  const used = new Set(rows.map(row => row.item_id));
  return <fieldset className="de-scope">
    <legend>{restoring ? "回復影響的需求" : "成果範圍"}</legend>
    {rows.map((row, index) => {
      const original = source?.find(item => item.item_id === row.item_id);
      const excluded = original && !original.included;
      const partial = original?.coverage === "partial";
      const label = !row.included ? "延期原因" : restoring ? "受影響的成果" : "包含的成果";
      return <div className="de-row" key={index}>
        {original ? <strong>{original.title}</strong> :
          <ItemChoice items={items.filter(item => item.id === row.item_id || !used.has(item.id))}
            value={row.item_id} onChange={e => change(index, { item_id: e.target.value })} />}
        <label>範圍<select aria-label="範圍" value={row.included ? row.coverage : "deferred"}
          disabled={excluded} onChange={e => changeCoverage(index, e.target.value)}>
          <option value="partial">部分成果</option>
          {!partial && <option value="full">整項成果</option>}
          <option value="deferred">延期</option>
        </select></label>
        {!source && rows.length > 1 && <button type="button" className="icon-button" title="移除" aria-label="移除"
          onClick={() => setRows(rows.filter((_, i) => i !== index))}><Icon name="close" size={16}/></button>}
        <label className="de-outcome">{label}
          <textarea aria-label={label} rows={2} required maxLength={1000} value={row.outcome}
            readOnly={excluded || (partial && row.included)}
            placeholder={!row.included ? "例如匯出功能仍待驗收" : row.coverage === "partial" ? "寫下本次包含的部分及剩餘項目" : ""}
            onChange={e => change(index, { outcome: e.target.value })} />
        </label>
      </div>;
    })}
    {!source && rows.length < Math.min(30, items.length) && <button type="button" onClick={() => setRows([...rows, newRow()])}>
      <Icon name="plus" size={16}/>加入需求
    </button>}
  </fieldset>;
}
