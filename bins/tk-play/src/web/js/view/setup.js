//! The new-game form.
//!
//! Every field is drawn from `state.ui.setup`, and nothing else: the form is
//! not a second, hidden copy of the state that the submit handler goes
//! digging through. That is what lets the page repaint at any moment --
//! while an error banner appears, say -- without resetting a menu Gonza has
//! just chosen. Menus are rebuilt only when the list of options itself
//! changed, and text fields are only written when their value really
//! differs, so neither an open dropdown nor a caret is ever disturbed.

import { $, setText, setValue, setChecked, setDisabled, setDisplay, setOptions } from '../dom.js';
import * as model from '../model.js';
import { state } from '../model.js';

function setRadio(name, value) {
  document.querySelectorAll(`input[name=${name}]`).forEach((r) => setChecked(r, r.value === value));
}

export function renderSetup() {
  if (!state.discovery) return;
  const f = state.ui.setup;
  const external = f.mode === 'external';

  setRadio('f-mode', f.mode);
  setDisplay($('f-external-row'), external);
  setText($('f-color-label'), external
    ? 'Tu color en la partida real (el que tú juegas online, directamente)'
    : 'Tu color');
  setValue($('f-rival'), f.rival);
  setValue($('f-platform'), f.platform);

  setOptions($('f-ruleset'), model.rulesetOptions(), f.ruleset);
  setValue($('f-color'), f.color);
  setOptions($('f-level'), model.levelOptions(f.ruleset), f.level);

  const spec = model.fileSpec(f.ruleset, f.level);
  const hasFiles = spec.options.length > 0;
  setDisplay($('f-file-row'), hasFiles);
  if (hasFiles) {
    setText($('f-file-label'), spec.label);
    setOptions($('f-file'), spec.options, f.file);
  }

  const books = model.bookOptions();
  setDisplay($('f-book-row'), books.length > 0);
  if (books.length > 0) {
    setOptions($('f-book'), books, f.book);
    setChecked($('f-book-enable'), f.bookEnabled);
    setDisabled($('f-book'), !f.bookEnabled);
    // Varying the openings and looking at the book only mean anything once
    // there is a book in play.
    setDisplay($('f-vary').parentElement, f.bookEnabled);
    setDisplay($('btn-book-open'), f.bookEnabled, 'inline-block');
    setChecked($('f-vary'), f.varyOpenings);
  }

  const clock = f.tcMode === 'clock';
  setRadio('f-tc-mode', f.tcMode);
  setDisplay($('f-movetime-row'), !clock);
  setDisplay($('f-clock-row'), clock);
  setValue($('f-movetime'), f.movetimeMs);
  setValue($('f-clock-base'), f.clockBaseMin);
  setValue($('f-clock-inc'), f.clockIncSec);

  setDisabled($('f-submit'), state.ui.submitting);
}
