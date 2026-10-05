//! Which actions are available right now. Three buttons, one source of
//! truth: the model already knows whether a request is in flight and what
//! the position allows, so this only writes `disabled`.

import { $, setDisabled } from '../dom.js';
import * as model from '../model.js';

export function renderControls() {
  setDisabled($('btn-hint'), model.hintDisabled());
  setDisabled($('btn-resign'), model.resignDisabled());
  setDisabled($('btn-undo'), model.undoDisabled());
  setDisabled($('btn-save-external'), model.externalSaveDisabled());
}
