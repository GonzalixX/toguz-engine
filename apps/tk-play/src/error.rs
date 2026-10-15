//! The error type of the JSON API: a human-readable message plus a stable,
//! machine-readable code.
//!
//! The page shows `message` to the player and never parses it; anything it
//! has to decide on goes through `code`. Codes are part of the API contract
//! (`{"ok":false,"code":"...","error":"..."}`):
//!
//! | code | meaning |
//! |---|---|
//! | `bad-request` | a missing, malformed or unknown request parameter (the default) |
//! | `no-game` | there is no game in progress |
//! | `game-over` | the game has already ended |
//! | `not-your-turn` | the human player is not the side to move |
//! | `not-engine-turn` | the engine is not the side to move |
//! | `engine-busy` | a search is already running |
//! | `no-search` | nothing to cancel: no search is running |
//! | `illegal-move` | the move is not legal in the current position |
//! | `stale-position` | the request was for a position that is no longer the current one (HTTP 409) |
//! | `engine-failed` | the engine could not start, did not answer or crashed |
//! | `undo-unavailable` | undo is not possible in this game |
//! | `not-over` | the game must be over before it can be saved |
//! | `external-session` | the action is for ordinary games, this one is an external session |
//! | `not-external` | the action is for external sessions, this game is an ordinary one |
//! | `not-found` | unknown API route |

use std::fmt;

/// An API failure: a stable `code` (see the module table) and a message for
/// the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ApiError {
    /// The machine-readable code.
    pub code: &'static str,
    /// The human-readable explanation.
    pub message: String,
}

impl ApiError {
    /// An error with an explicit `code`.
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        ApiError {
            code,
            message: message.into(),
        }
    }
}

/// A bare message is a `bad-request`: the code every parsing and validation
/// failure carries unless something more specific is said.
impl From<String> for ApiError {
    fn from(message: String) -> Self {
        ApiError::new("bad-request", message)
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}
