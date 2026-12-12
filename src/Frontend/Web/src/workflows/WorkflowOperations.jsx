import React, {createContext, useContext, useLayoutEffect, useRef, useState} from 'react';
import {sendPreparedOperation} from './api';
import {Dialog} from '../ui.jsx';

import './workflow.css';

const OperationContext = createContext(null);

export function useWorkflowOperations() {
  return useContext(OperationContext);
}

// The workspace outlives individual cards, the quick-create form and board views.
export function WorkflowOperations({children}) {
  const [pendingOp, setPendingOp] = useState(null);
  const active = useRef(null);
  const locked = Boolean(pendingOp);

  // A lost receipt is held in this tab. Protect the original product and target
  // across app navigation, browser history and accidental page reloads.
  useLayoutEffect(() => {
    if (!locked) return;
    const address = location.href;
    function prevent(event) { event.preventDefault(); }
    function warn(event) { event.preventDefault(); event.returnValue = ''; }
    function restore(event) {
      if (location.href !== address) history.replaceState(history.state, '', address);
      event.stopImmediatePropagation();
    }
    window.addEventListener('beforeunload', warn);
    window.addEventListener('board:before-navigation', prevent);
    window.navigation?.addEventListener('navigate', prevent);
    window.addEventListener('popstate', restore, true);
    window.addEventListener('hashchange', restore, true);
    return () => {
      window.removeEventListener('beforeunload', warn);
      window.removeEventListener('board:before-navigation', prevent);
      window.navigation?.removeEventListener('navigate', prevent);
      window.removeEventListener('popstate', restore, true);
      window.removeEventListener('hashchange', restore, true);
    };
  }, [locked]);

  async function send(request) {
    setPendingOp({...request, status:'in_flight', message:'送出請求中，等待確認回條…'});
    const result = await sendPreparedOperation(request);
    if (result.outcome === 'ambiguous') {
      setPendingOp({...request, status:'ambiguous', message:result.message});
      return;
    }
    active.current(result);
    active.current = null;
    setPendingOp(null);
  }

  function submit(request, source) {
    if (active.current) return Promise.resolve(null);
    // The caller can finish its original action only after a definitive receipt.
    return new Promise(resolve => {
      active.current = resolve;
      send({...request, source});
    });
  }

  function blockNavigation(event) {
    event.preventDefault();
    event.stopPropagation();
  }

  // A modal editor makes everything behind it inert, including the global retry control.
  const retryDialog = pendingOp?.method === 'POST' && pendingOp.status === 'ambiguous';
  const notice = pendingOp && <div role="status" className={retryDialog ? 'wf-stack' : 'wf-pending'}
        data-testid={pendingOp.source === 'pbi' ? 'pbi-pending-op' : 'board-pending-operation'}>
      <strong>正在確認操作結果，已暫停切換與其他寫入</strong>
      <details><summary>操作識別資訊</summary>
        <div className="wf-id">{pendingOp.operationId} · {pendingOp.label}</div>
      </details>
      <div>{pendingOp.message} 請留在本頁，重新載入會失去待確認的請求。</div>
      {pendingOp.status === 'ambiguous' &&
        <button type="button" className="primary" onClick={()=>send(pendingOp)}>
          重送相同請求
        </button>}
    </div>;
  return <OperationContext.Provider value={{pendingOp, submit}}>
    {retryDialog ? <Dialog title="確認操作結果" locked>{notice}</Dialog> : notice}
    <fieldset style={{display:'contents'}} disabled={Boolean(pendingOp)}
        onClickCapture={pendingOp ? blockNavigation : undefined}>
      {children}
    </fieldset>
  </OperationContext.Provider>;
}
