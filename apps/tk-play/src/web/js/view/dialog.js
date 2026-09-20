//! The page's own modal.
//!
//! The page never calls `window.confirm` or `window.prompt`: a native modal
//! freezes the renderer (screenshots and any scripted interaction stop
//! responding) and looks nothing like the rest of the page. Everything that
//! needs an answer is drawn here from `state.ui.dialog`, and the answer goes
//! back to the controller over the bus.
//!
//! The dialog is rebuilt only when the model hands over a different
//! description, never on an unrelated repaint: rewriting the text field
//! would throw away whatever the human player had typed into it.

import { $, el, setText, setDisplay, replaceChildren } from '../dom.js';
import { emit } from '../bus.js';
import { state } from '../model.js';

let rendered = null;

export function renderDialog() {
  const spec = state.ui.dialog;
  if (spec === rendered) return;
  rendered = spec;

  const backdrop = $('dialog-backdrop');
  const input = $('dialog-input');
  if (!spec) {
    backdrop.classList.remove('open');
    replaceChildren($('dialog-actions'), []);
    setDisplay(input, false);
    return;
  }

  setText($('dialog-title'), spec.title);
  setText($('dialog-body'), spec.body || '');
  setDisplay($('dialog-body'), !!spec.body);

  if (spec.input) {
    setDisplay(input, true);
    input.placeholder = spec.input.placeholder || '';
    input.value = spec.input.value || '';
  } else {
    setDisplay(input, false);
  }

  const actions = $('dialog-actions');
  replaceChildren(actions, spec.actions.map((a, i) => {
    const btn = el('button', a.kind || '', a.label);
    btn.addEventListener('click', () => emit('dialogAction', { index: i, input: input.value }));
    return btn;
  }));

  backdrop.classList.add('open');
  window.setTimeout(() => {
    if (state.ui.dialog !== spec) return;
    if (spec.input) {
      input.focus();
      input.select();
    } else {
      const first = actions.querySelector('button');
      if (first) first.focus();
    }
  }, 0);
}

/// The text currently in the dialog's field. The field is a genuine input,
/// so what it holds is read when an action is taken, not mirrored into the
/// model on every keystroke.
export function dialogInputValue() {
  return $('dialog-input').value;
}
