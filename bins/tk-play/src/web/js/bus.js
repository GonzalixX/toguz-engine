//! The one channel a view may use to talk back to the controller.
//!
//! Static elements (the buttons and the form) are wired by the controller
//! itself, which has their ids. Nodes the view builds on the fly -- a pit
//! cell, a dialog's action buttons -- cannot be wired from outside, so they
//! announce the gesture here and the controller decides what it means. A
//! view never calls the controller, the model or the API directly.

const handlers = new Map();

/// Registers the controller's handler for an intent. One handler per name:
/// these are commands, not notifications.
export function on(name, handler) {
  handlers.set(name, handler);
}

export function emit(name, payload) {
  const handler = handlers.get(name);
  if (handler) handler(payload);
}
