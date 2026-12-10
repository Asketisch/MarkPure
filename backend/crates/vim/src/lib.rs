//! 纯 Rust Vim 模式状态机（Apache-2.0）。

pub mod motions;
pub mod objects;
pub mod operators;
pub mod parser;
#[cfg(test)]
mod tests;
pub mod types;

pub use motions::{MotionRange, VisualLineHelper, motion_range};
pub use objects::text_object_range;
pub use operators::{VimOutcome, execute_command};
pub use parser::{ParseResult, parse_ex_text, serialize_pending, try_parse_command};
pub use types::{
    CaretShape, ExCmd, InsertVariant, MAX_COUNT, Motion, ObjectModifier, Operator, PendingBuffer,
    Register, SpecialKey, TextObject, VimCommand, VimKey, VimMode, VimState, VisualKind,
};
