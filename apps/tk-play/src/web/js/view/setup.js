//! The new-game form.
//!
//! Every field is drawn from `state.ui.setup`, and nothing else: the form is
//! not a second, hidden copy of the state that the submit handler goes
//! digging through. That is what lets the page repaint at any moment --
//! while an error banner appears, say -- without resetting a menu the human player has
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
  const resuming = f.mode === 'resume';
  // Two independent things named "external": starting a *fresh* session as
  // external (`f.mode === 'external'`) and continuing a *resumed* one as
  // external (`resuming && f.resumeExternal`, its own nested choice --
  // `docs/plans/fase-7.md`'s task for this file). Both show the very same
  // rival/platform fields and the very same colour explanation, so `external`
  // below means "either of those", and only `resuming` on its own decides
  // whether the nested selector itself is shown.
  const resumingExternal = resuming && f.resumeExternal;
  const external = f.mode === 'external' || resumingExternal;

  setRadio('f-mode', f.mode);
  setDisplay($('f-external-row'), external);
  setDisplay($('f-resume-row'), resuming);
  if (resuming) {
    const games = state.discovery.resumableGames || [];
    setOptions(
      $('f-resume-tkn'),
      games.map((g) => ({ value: g.stem, label: `${g.stem} (${g.ruleset})` })),
      f.resumeStem,
    );
    setText(
      $('f-resume-note'),
      games.length === 0
        ? 'No se ha encontrado ninguna partida guardada en experiments/results/manual/.'
        : '',
    );
    setRadio('f-resume-external', f.resumeExternal ? 'external' : 'normal');
    setText(
      $('f-resume-hint-note'),
      f.resumeHintRecorded
        ? 'Modo, rival, plataforma y color propuestos desde el fichero guardado de esta sesión.'
        : (f.rival
          ? `Esta partida no guarda su propio modo: se propone «${f.rival}» como rival (deducido de los nombres de la partida), pero la plataforma no se pudo recuperar del fichero -- escríbela si continúas en modo externo.`
          : 'Esta partida no guarda su propio modo ni rival/plataforma; complétalos tú si continúas en modo externo.'),
    );
  }
  setText($('f-color-label'), external ? 'Tu color en la partida real' : 'Tu color');
  setText(
    $('f-color-note'),
    external
      ? 'El color con el que tú juegas online, directamente -- no el que aparece en el tablero de aquí, que es el del rival (tú lo transcribes).'
      : 'El color con el que juegas tú en el tablero.',
  );
  setValue($('f-rival'), f.rival);
  setValue($('f-platform'), f.platform);

  setOptions($('f-ruleset'), model.rulesetOptions(), f.ruleset);
  // The saved game's own header decides the ruleset while resuming; the menu
  // still shows it (so the human player can see which one it is), just not as a choice.
  setDisabled($('f-ruleset'), resuming);
  setText($('f-ruleset-note'), model.rulesetNote(f.ruleset));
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
  const unlimited = f.tcMode === 'none';
  setRadio('f-tc-mode', f.tcMode);
  setDisplay($('f-movetime-row'), !clock);
  setDisplay($('f-clock-row'), clock);
  setValue($('f-movetime'), f.movetimeMs);
  setValue($('f-clock-base'), f.clockBaseMin);
  setValue($('f-clock-inc'), f.clockIncSec);
  setText(
    $('f-tc-note'),
    unlimited
      ? 'El motor sigue usando este tiempo por jugada; tu propio reloj no existe, así que nunca puedes perder por tiempo.'
      : '',
  );

  setDisabled($('f-submit'), state.ui.submitting || (resuming && !f.resumeStem));
}
