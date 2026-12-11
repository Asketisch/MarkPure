//! Vim 模式状态机核心数据类型。

use serde::{Deserialize, Serialize};

/// 6 种 Vim 模式（对应状态栏色块与光标形态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VimMode {
    Normal,
    Insert,
    Visual,
    VisualLine,
    VisualBlock,
    Replace,
}

impl VimMode {
    pub fn is_visual(self) -> bool {
        matches!(self, Self::Visual | Self::VisualLine | Self::VisualBlock)
    }

    pub fn caret_shape(self, focused: bool) -> CaretShape {
        if !focused {
            return CaretShape::Hollow;
        }
        match self {
            Self::Insert => CaretShape::Bar,
            Self::Replace => CaretShape::Underline,
            Self::Normal | Self::Visual | Self::VisualLine | Self::VisualBlock => CaretShape::Block,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaretShape {
    Bar,
    Block,
    Underline,
    Hollow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    Delete,
    Change,
    Yank,
    Indent,
    Outdent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertVariant {
    I,
    BigI,
    A,
    BigA,
    O,
    BigO,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualKind {
    Char,
    Line,
    Block,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordForward,
    WordBackward,
    BigWordForward,
    BigWordBackward,
    EndForward,
    EndBackward,
    LineStart,
    LineEnd,
    FirstNonBlank,
    DocStart,
    DocEnd,
    FindChar,
    FindCharBack,
    ToChar,
    ToCharBack,
    ParagraphForward,
    ParagraphBackward,
    SentenceForward,
    SentenceBackward,
    MatchingBracket,
    ScreenTop,
    ScreenMiddle,
    ScreenBottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextObject {
    Word,
    Sentence,
    Paragraph,
    StringDouble,
    StringSingle,
    StringTick,
    Paren,
    Brace,
    Bracket,
    Angle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectModifier {
    Inner,
    Around,
}

/// 规范化的输入按键。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VimKey {
    Char(char),
    Ctrl(char),
    Meta(char),
    Special(SpecialKey),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialKey {
    Escape,
    Enter,
    Backspace,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

/// Ex 命令行指令。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExCmd {
    Write,
    Quit { force: bool },
    WriteQuit,
    Reload,
    Edit { path: String },
    Buffer { index: usize },
}

/// 等待后续按键的中间状态。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PendingBuffer {
    #[default]
    Idle,
    Count(usize),
    Operator {
        op: Operator,
        count: usize,
        post_count: Option<usize>,
    },
    OperatorObject {
        op: Operator,
        count: usize,
        modifier: ObjectModifier,
    },
    GPrefix {
        count: Option<usize>,
        op: Option<Operator>,
    },
    FindChar {
        motion: Motion,
        count: usize,
        op: Option<Operator>,
    },
    ReplaceChar {
        count: usize,
    },
    Ex {
        text: String,
    },
    IndentPrefix {
        right: bool,
        count: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VimCommand {
    Move {
        motion: Motion,
        count: usize,
        find_char: Option<char>,
    },
    OperatorMotion {
        op: Operator,
        count: usize,
        motion: Motion,
        find_char: Option<char>,
    },
    OperatorLine {
        op: Operator,
        count: usize,
    },
    OperatorTextObject {
        op: Operator,
        count: usize,
        obj: TextObject,
        modifier: ObjectModifier,
    },
    DeleteChar {
        count: usize,
        before: bool,
    },
    ReplaceChar {
        ch: char,
        count: usize,
    },
    JoinLines {
        count: usize,
    },
    Paste {
        before: bool,
        count: usize,
    },
    Undo,
    Redo,
    EnterInsert {
        variant: InsertVariant,
    },
    EnterReplace,
    EnterVisual {
        kind: VisualKind,
    },
    ExitToNormal,
    VisualOperator {
        op: Operator,
    },
    VisualInsert {
        append: bool,
    },
    Ex(ExCmd),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Register {
    pub text: String,
    pub linewise: bool,
}

pub const MAX_COUNT: usize = 999;

/// Vim 状态机完整状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VimState {
    pub enabled: bool,
    pub mode: VimMode,
    pub pending: PendingBuffer,
    pub register: Option<Register>,
    pub visual_anchor: Option<usize>,
    pub is_composing: bool,
    pub last_ex_error: Option<String>,
}

impl Default for VimState {
    fn default() -> Self {
        Self::new(false)
    }
}

impl VimState {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            mode: VimMode::Normal,
            pending: PendingBuffer::Idle,
            register: None,
            visual_anchor: None,
            is_composing: false,
            last_ex_error: None,
        }
    }

    pub fn is_parser_active(&self) -> bool {
        self.enabled && !self.is_composing && !matches!(self.mode, VimMode::Insert | VimMode::Replace)
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.mode = VimMode::Normal;
        self.pending = PendingBuffer::Idle;
        self.visual_anchor = None;
    }

    pub fn set_composing(&mut self, composing: bool) {
        self.is_composing = composing;
        if composing {
            self.pending = PendingBuffer::Idle;
        }
    }
}
