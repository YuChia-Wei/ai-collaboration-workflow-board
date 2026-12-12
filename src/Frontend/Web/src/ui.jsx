import React, { useEffect, useId, useLayoutEffect, useRef } from "react";

const paths={
settings:'M4 7h3m4 0h9M4 17h9m4 0h3 M11 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0 M17 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0',
grip:'M9 5h.2M15 5h.2M9 12h.2M15 12h.2M9 19h.2M15 19h.2',
refresh:'M20 10a8 8 0 1 0 0 5M20 4v6h-6',
home:'M3 10 12 3l9 7v10H15v-7H9v7H3Z',search:'M17 17l4 4M18 10a8 8 0 1 1-16 0 8 8 0 1 1 16 0',
tree:'M3 4h6v6H3zM15 14h6v6h-6zM6 10v5q0 2 2 2h7M13 6h8M13 9h5',
board:'M4 3h16q1 0 1 1v16q0 1-1 1H4q-1 0-1-1V4q0-1 1-1ZM8 7v9m4-9v5m4-5v7',
cube:'M3 7l9-5 9 5v10l-9 5-9-5ZM3 7l9 5 9-5m-9 5v10M7.5 4.5l9 5',
plant:'M12 21C12 10 8 6 3 6c0 6 3 9 8 9m1-2C12 6 16 3 21 3c0 6-3 10-9 10',
book:'M12 6Q8 3 2 5v14q6-2 10 1 4-3 10-1V5q-6-2-10 1v14',
switch:'M8 9l4-4 4 4m0 6-4 4-4-4',right:'m9 6 6 6-6 6',go:'M4 12h16m-7-7 7 7-7 7',back:'M20 12H4m7-7-7 7 7 7',down:'m6 9 6 6 6-6',
plus:'M5 12h14M12 5v14',close:'m6 6 12 12M6 18 18 6',menu:'M3 5h18M3 12h18M3 19h18',
link:'M9 15l6-6m-5-2 2-2a5 5 0 1 1 7 7l-2 2m-3 3-2 2a5 5 0 1 1-7-7l2-2',
clock:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 6v6l4 2',
flag:'M5 21V4q3-2 7 0t8 0v10q-4 2-8 0t-7 0',
calendar:'M4 5h16q1 0 1 1v14H3V6q0-1 1-1M8 3v4m8-4v4M3 10h18M7 15h4',
layers:'m2 7 10-5 10 5-10 5Zm0 5 10 5 10-5M2 17l10 5 10-5',
pending:'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0',doing:'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 6a6 6 0 0 1 0 12Z',
block:'M8 3h8l5 5v8l-5 5H8l-5-5V8ZM8 12h8',done:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M7.5 12l3.5 3.5 6-7',
note:'M6 3h9l4 4v14H5V3ZM9 11h6m-6 4h5M14 3v5h5',
branch:'M8 5a2 2 0 1 1-4 0 2 2 0 1 1 4 0M8 19a2 2 0 1 1-4 0 2 2 0 1 1 4 0M20 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M6 7v10m0 0c0-6 12-1 12-8',
user:'M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0M4 20q0-6 8-6t8 6',check:'m5 12 5 5L20 7'
};

export function Icon({name, size=18, ...props}) {
  return <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24"
    fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" {...props}>
    <path d={paths[name]} />
  </svg>;
}

export function Logo() {
  return <svg width="28" height="28" viewBox="0 0 28 28" aria-hidden="true"><rect width="28" height="28" rx="8" fill="#4b4dce"/><path fill="#fff" d="M4 8h4.7l3.8 9.4-2.3 5zM10.3 5.8H15l5.1 11.6-2.3 5.1Z"/><path fill="#bfc6ff" d="M16.7 6H24l-3.6 8.3Z"/></svg>;
}

export function FlightArt() {
  return <svg className="flight-art" aria-hidden="true" viewBox="0 0 325 132" preserveAspectRatio="xMaxYMid meet">
<path d="M2 106c59-1 103-70 128-46 24 23-48 43-32 19s71-14 99-29" fill="none" stroke="#979bee" strokeWidth="1.8" strokeDasharray="4 5"/>
<path fill="#d9dfff" d="M174 111l49-42 19 13 83-65v115H168Z" opacity=".5"/>
<path d="M144 132c8-20 26-22 38-17 3-19 21-24 30-20 19-40 57-34 65-18 16-8 29-4 33 11l15-2v46Z" fill="#d0d7ff"/>
<path d="M201 132c13-19 29-24 46-19 8-14 19-18 30-13 7-17 35-21 48-10v42Z" fill="#f4f6ff"/>
<path fill="#a6b1ff" d="M165 43l103-22-71 42-3 23-7-29Z"/><path fill="#4246bb" d="M194 86l3-23 71-42Z"/>
<path fill="#6c71ed" d="M197 63l71-42-43 62Z"/><path fill="#fff" d="M165 43l103-22-80 36Z"/>
<path d="M126 26h10m-5-5v10m138 22h12m-6-6v12M77 48h6m-3-3v6" stroke="#a7aeef" strokeWidth="2" strokeLinecap="round"/>
<g fill="#fff"><circle cx="147" cy="85" r="3"/><circle cx="295" cy="34" r="3"/><circle cx="189" cy="20" r="2.5"/></g></svg>;
}

export function ProductBadge({id}) {
  const index = parseInt(id.slice(-2), 16) || 0;
  return <span className={"product-badge tone-" + index % 4}>
    <Icon name={["plant", "book", "cube", "layers"][index % 4]}/>
  </span>;
}

export function boardLink(id, board, params = {}) {
  return "?" + new URLSearchParams({board, ...params}) + "#" + encodeURIComponent(id);
}

// Remember only an already displayed selection, scoped to this tab and product.
export function useRecent(kind, id, title) {
  useEffect(() => {
    if (id && title) window.dispatchEvent(new CustomEvent("board:visited", {
      detail: { product: location.hash.slice(1), kind, id, title }
    }));
  }, [kind, id, title]);
}

// A native dialog receives backdrop events on the dialog itself, just like its padding.
function onBackdrop(event) {
  if (event.target !== event.currentTarget) return false;
  const {left, right, top, bottom} = event.currentTarget.getBoundingClientRect();
  return event.clientX < left || event.clientX >= right || event.clientY < top || event.clientY >= bottom;
}

export function Dialog({title, children, onDismiss, locked = false, confirmEdits = false}) {
  const ref = useRef(null);
  const pressedOutside = useRef(false);
  const edited = useRef(false);
  const label = useId();
  function dismiss(checkEdits = confirmEdits) {
    if (!locked && (!checkEdits || !edited.current || window.confirm("捨棄尚未儲存的修改並關閉視窗？"))) onDismiss();
  }
  useLayoutEffect(() => {
    const element = ref.current;
    element.showModal();
    element.querySelector("input:enabled, select:enabled, textarea:enabled")?.focus({preventScroll:true});
    return () => element.close();
  }, []);
  return <dialog className="board-dialog" aria-labelledby={label} ref={ref}
    onChangeCapture={event => {
      if (event.target.form || event.target.tagName === "TEXTAREA") edited.current = true;
    }}
    onPointerDownCapture={event => {
      pressedOutside.current = !locked && event.isPrimary && event.button === 0 && onBackdrop(event);
    }}
    onPointerCancel={() => { pressedOutside.current = false; }}
    onClick={event => {
      const outside = pressedOutside.current && onBackdrop(event);
      pressedOutside.current = false;
      if (outside) dismiss(true);
    }}
    onCancel={event => { event.preventDefault(); dismiss(); }}>
    <div className="bar">
      <h2 id={label}>{title}</h2>
      {!locked && <button type="button" aria-label="關閉視窗" className="icon-button" onClick={()=>dismiss()}><Icon name="close"/></button>}
    </div>
    {children}
  </dialog>;
}
