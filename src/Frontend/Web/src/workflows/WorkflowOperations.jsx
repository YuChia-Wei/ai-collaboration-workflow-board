import React, {createContext, useContext, useRef, useState} from 'react';
import {sendPreparedOperation, styles} from './api';

const OperationContext = createContext(null);

export function useWorkflowOperations() {
  return useContext(OperationContext);
}

// The workspace outlives individual cards, the quick-create form and board views.
export function WorkflowOperations({children}) {
  const [pendingOp, setPendingOp] = useState(null);
  const active = useRef(null);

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

  return <OperationContext.Provider value={{pendingOp, submit}}>
    {pendingOp && <div role="status" style={styles.warnBanner}
        data-testid={pendingOp.source === 'pbi' ? 'pbi-pending-op' : 'board-pending-operation'}>
      <strong>等待操作確認回條，本頁已暫停其他寫入操作</strong>
      <div>Operation ID：<span style={styles.mono}>{pendingOp.operationId}</span> · {pendingOp.label}</div>
      <div>{pendingOp.message}</div>
      {pendingOp.status === 'ambiguous' &&
        <button type="button" style={styles.primaryButton} onClick={()=>send(pendingOp)}>
          重送相同請求
        </button>}
    </div>}
    <fieldset style={{display:'contents'}} disabled={Boolean(pendingOp)}
        onClickCapture={pendingOp ? blockNavigation : undefined}>
      {children}
    </fieldset>
  </OperationContext.Provider>;
}
