//! Ex 命令行解析器与暂存状态序列化。

use crate::types::*;

/// 解析状态栏显示用的暂存按键文本（如 `"3d"`、`":wq"`）。
pub fn serialize_pending(state: &VimState) -> String {
    match &state.pending {
        PendingBuffer::Idle => String::new(),
        PendingBuffer::Count(n) => n.to_string(),
        PendingBuffer::Operator { op, count, post_count } => {
            let op_ch = operator_char(*op);
            let pre = if *count > 1 { count.to_string() } else { String::new() };
            let post = post_count.map(|c| c.to_string()).unwrap_or_default();
            format!("{pre}{op_ch}{post}")
        }
        PendingBuffer::OperatorObject { op, count, modifier } => {
            let op_ch = operator_char(*op);
            let m = match modifier {
                ObjectModifier::Inner => 'i',
                ObjectModifier::Around => 'a',
            };
            if *count > 1 {
                format!("{count}{op_ch}{m}")
            } else {
                format!("{op_ch}{m}")
            }
        }
        PendingBuffer::GPrefix { count, .. } => {
            count.map(|c| format!("{c}g")).unwrap_or_else(|| "g".to_string())
        }
        PendingBuffer::FindChar { motion, .. } => match motion {
            Motion::FindChar => "f".to_string(),
            Motion::FindCharBack => "F".to_string(),
            Motion::ToChar => "t".to_string(),
            Motion::ToCharBack => "T".to_string(),
            _ => String::new(),
        },
        PendingBuffer::ReplaceChar { .. } => "r".to_string(),
        PendingBuffer::Ex { text } => format!(":{text}"),
        PendingBuffer::IndentPrefix { right, .. } => if *right { ">" } else { "<" }.to_string(),
    }
}

fn operator_char(op: Operator) -> char {
    match op {
        Operator::Delete => 'd',
        Operator::Change => 'c',
        Operator::Yank => 'y',
        Operator::Indent => '>',
        Operator::Outdent => '<',
    }
}

/// 解析 Ex 命令行字符串（不含前导冒号）。
pub fn parse_ex_text(raw: &str) -> Result<ExCmd, String> {
    let trimmed = raw.trim();
    match trimmed {
        "w" | "write" => Ok(ExCmd::Write),
        "q" | "quit" => Ok(ExCmd::Quit { force: false }),
        "q!" | "quit!" => Ok(ExCmd::Quit { force: true }),
        "wq" | "x" => Ok(ExCmd::WriteQuit),
        "e" => Ok(ExCmd::Reload),
        _ if trimmed.starts_with("e ") => {
            let path = trimmed[2..].trim().to_string();
            if path.is_empty() {
                Ok(ExCmd::Reload)
            } else {
                Ok(ExCmd::Edit { path })
            }
        }
        _ if trimmed.starts_with('b') => {
            let rest = trimmed.strip_prefix("buffer").unwrap_or(&trimmed[1..]).trim();
            if let Ok(index) = rest.parse::<usize>()
                && index >= 1
            {
                return Ok(ExCmd::Buffer { index });
            }
            Err(format!("Unknown ex command: :{trimmed}"))
        }
        _ => Err(format!("Unknown ex command: :{trimmed}")),
    }
}
