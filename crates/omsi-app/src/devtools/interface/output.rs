//! What the developer tools take from the rest of the game: the game itself (their
//! `impl App` parts) and the graphics backend, which decides whether they are drawn.

pub(in crate::devtools) use crate::core::app::App;
pub(in crate::devtools) use crate::output::Backend;
