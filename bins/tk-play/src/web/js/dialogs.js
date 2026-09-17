//! Asking a question and waiting for the answer.
//!
//! The model holds *what* modal is open (data the view can draw); who is
//! waiting for the answer is a conversation between the controller and
//! itself, so the pending promise lives here. Callers just `await
//! openDialog(...)` and get the value of whichever action was pressed, or
//! `cancelValue` for Escape and for a click on the backdrop.

import * as model from './model.js';
import { on } from './bus.js';
import { dialogInputValue } from './view/dialog.js';

let resolver = null;
let cancelValue = null;
let openSpec = null;

function settle(value) {
  if (!resolver) return;
  const resolve = resolver;
  resolver = null;
  openSpec = null;
  model.setDialog(null);
  resolve(value);
}

/// Opens the page's own modal. `input` (optional) adds a text field whose
/// contents are passed to `actions[i].withInput` entries instead of their
/// `value`.
export function openDialog(opts) {
  settle(cancelValue);
  cancelValue = 'cancelValue' in opts ? opts.cancelValue : null;
  openSpec = {
    title: opts.title,
    body: opts.body || '',
    input: opts.input || null,
    actions: opts.actions,
  };
  model.setDialog(openSpec);
  return new Promise((resolve) => { resolver = resolve; });
}

export function cancelDialog() {
  settle(cancelValue);
}

export function dialogIsOpen() {
  return resolver !== null;
}

/// Enter in the text field takes the primary action -- the first one drawn
/// without a `kind`, i.e. neither secondary nor dangerous.
export function takePrimaryAction() {
  if (!openSpec) return;
  const action = openSpec.actions.find((a) => !a.kind);
  if (!action) return;
  settle(action.withInput ? dialogInputValue() : action.value);
}

on('dialogAction', ({ index, input }) => {
  if (!openSpec) return;
  const action = openSpec.actions[index];
  settle(action.withInput ? input : action.value);
});
