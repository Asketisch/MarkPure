//! 轻量级纯 Rust TeX 数学公式解析器（覆盖常用公式、上下标、分式、根号、定界符与矩阵）。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentKind {
    Hat,
    Bar,
    Overline,
    Underline,
    Vec,
    Tilde,
    Dot,
    Ddot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatrixDelim {
    None,
    Paren,
    Bracket,
    Brace,
    Bar,
    Cases,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MathNode {
    Row(Vec<MathNode>),
    Text {
        text: String,
        upright: bool,
        large_op: bool,
    },
    Space(f32),
    Frac {
        num: Box<MathNode>,
        den: Box<MathNode>,
        bar: bool,
    },
    Sqrt {
        index: Option<Box<MathNode>>,
        body: Box<MathNode>,
    },
    Script {
        base: Box<MathNode>,
        sup: Option<Box<MathNode>>,
        sub: Option<Box<MathNode>>,
    },
    Delim {
        left: String,
        right: String,
        body: Box<MathNode>,
    },
    Accent {
        kind: AccentKind,
        body: Box<MathNode>,
    },
    Matrix {
        delim: MatrixDelim,
        rows: Vec<Vec<MathNode>>,
    },
}

pub fn parse_tex(input: &str) -> MathNode {
    let mut p = TexParser {
        src: input,
        pos: 0,
    };
    p.parse_sequence(StopAt::Eof)
}

#[derive(PartialEq, Eq)]
enum StopAt<'a> {
    Eof,
    Brace,
    Right,
    EndEnv(&'a str),
}

struct TexParser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> TexParser<'a> {
    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_ascii_whitespace() {
                self.bump();
            } else {
                break;
            }
        }
    }

    fn starts_with(&self, pat: &str) -> bool {
        self.rest().starts_with(pat)
    }

    fn parse_sequence(&mut self, stop: StopAt<'_>) -> MathNode {
        let mut nodes = Vec::new();
        loop {
            self.skip_ws();
            let Some(ch) = self.peek() else {
                break;
            };
            match &stop {
                StopAt::Brace if ch == '}' => {
                    self.bump();
                    break;
                }
                StopAt::Right if self.starts_with("\\right") => {
                    break;
                }
                StopAt::EndEnv(env) => {
                    if ch == '&' || self.starts_with("\\\\") {
                        break;
                    }
                    let needle = format!("\\end{{{env}}}");
                    if self.starts_with(&needle) {
                        break;
                    }
                }
                _ => {}
            }
            if matches!(stop, StopAt::Eof) && ch == '}' {
                self.bump();
                continue;
            }
            if let Some(atom) = self.parse_scripted_atom() {
                nodes.push(atom);
            } else {
                break;
            }
        }
        simplify_row(nodes)
    }

    fn parse_scripted_atom(&mut self) -> Option<MathNode> {
        let base = self.parse_atom()?;
        let mut sup = None;
        let mut sub = None;
        loop {
            self.skip_ws();
            match self.peek() {
                Some('^') if sup.is_none() => {
                    self.bump();
                    sup = Some(Box::new(self.parse_arg()));
                }
                Some('_') if sub.is_none() => {
                    self.bump();
                    sub = Some(Box::new(self.parse_arg()));
                }
                _ => break,
            }
        }
        if sup.is_some() || sub.is_some() {
            Some(MathNode::Script {
                base: Box::new(base),
                sup,
                sub,
            })
        } else {
            Some(base)
        }
    }

    fn parse_arg(&mut self) -> MathNode {
        self.skip_ws();
        match self.peek() {
            Some('{') => {
                self.bump();
                self.parse_sequence(StopAt::Brace)
            }
            Some(_) => self.parse_atom().unwrap_or(MathNode::Row(Vec::new())),
            None => MathNode::Row(Vec::new()),
        }
    }

    fn parse_bracket_opt(&mut self) -> Option<MathNode> {
        self.skip_ws();
        if self.peek() != Some('[') {
            return None;
        }
        self.bump();
        let start = self.pos;
        let mut depth = 1usize;
        while let Some(c) = self.bump() {
            if c == '[' {
                depth += 1;
            } else if c == ']' {
                depth -= 1;
                if depth == 0 {
                    let inner = &self.src[start..self.pos - 1];
                    return Some(parse_tex(inner));
                }
            }
        }
        None
    }

    fn read_braced_raw(&mut self) -> String {
        self.skip_ws();
        if self.peek() != Some('{') {
            return self.bump().map(|c| c.to_string()).unwrap_or_default();
        }
        self.bump();
        let start = self.pos;
        let mut depth = 1usize;
        while let Some(c) = self.bump() {
            if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    return self.src[start..self.pos - 1].to_string();
                }
            }
        }
        self.src[start..].to_string()
    }

    fn parse_atom(&mut self) -> Option<MathNode> {
        self.skip_ws();
        let ch = self.peek()?;
        if ch == '{' {
            self.bump();
            return Some(self.parse_sequence(StopAt::Brace));
        }
        if ch == '\\' {
            self.bump();
            return Some(self.parse_command());
        }
        self.bump();
        if ch.is_ascii_digit() {
            let mut num = ch.to_string();
            while let Some(next) = self.peek() {
                if next.is_ascii_digit() {
                    num.push(next);
                    self.bump();
                } else {
                    break;
                }
            }
            return Some(MathNode::Text {
                text: num,
                upright: true,
                large_op: false,
            });
        }
        let upright = !ch.is_ascii_alphabetic();
        Some(MathNode::Text {
            text: ch.to_string(),
            upright,
            large_op: false,
        })
    }

    fn parse_delim_token(&mut self) -> String {
        self.skip_ws();
        if self.peek() == Some('\\') {
            self.bump();
            let name = self.read_cmd_name();
            match name.as_str() {
                "{" => "{".to_string(),
                "}" => "}".to_string(),
                "|" | "Vert" => "‖".to_string(),
                "langle" => "⟨".to_string(),
                "rangle" => "⟩".to_string(),
                "lfloor" => "⌊".to_string(),
                "rfloor" => "⌋".to_string(),
                "lceil" => "⌈".to_string(),
                "rceil" => "⌉".to_string(),
                _ => name,
            }
        } else {
            let ch = self.bump().unwrap_or('.');
            if ch == '.' { String::new() } else { ch.to_string() }
        }
    }

    fn read_cmd_name(&mut self) -> String {
        let Some(first) = self.bump() else {
            return String::new();
        };
        if !first.is_ascii_alphabetic() {
            return first.to_string();
        }
        let mut name = first.to_string();
        while let Some(c) = self.peek() {
            if c.is_ascii_alphabetic() {
                name.push(c);
                self.bump();
            } else {
                break;
            }
        }
        name
    }

    fn parse_command(&mut self) -> MathNode {
        let cmd = self.read_cmd_name();
        match cmd.as_str() {
            "" => MathNode::Row(Vec::new()),
            "," => MathNode::Space(0.18),
            ":" | ">" => MathNode::Space(0.24),
            ";" => MathNode::Space(0.30),
            "!" => MathNode::Space(-0.14),
            "quad" => MathNode::Space(0.85),
            "qquad" => MathNode::Space(1.65),
            "limits" | "nolimits" | "displaystyle" | "textstyle" => MathNode::Space(0.0),
            "frac" | "dfrac" | "tfrac" => MathNode::Frac {
                num: Box::new(self.parse_arg()),
                den: Box::new(self.parse_arg()),
                bar: true,
            },
            "binom" | "tbinom" | "dbinom" => MathNode::Delim {
                left: "(".into(),
                right: ")".into(),
                body: Box::new(MathNode::Frac {
                    num: Box::new(self.parse_arg()),
                    den: Box::new(self.parse_arg()),
                    bar: false,
                }),
            },
            "sqrt" => {
                let index = self.parse_bracket_opt().map(Box::new);
                let body = Box::new(self.parse_arg());
                MathNode::Sqrt { index, body }
            }
            "left" => {
                let left = self.parse_delim_token();
                let body = self.parse_sequence(StopAt::Right);
                let right = if self.starts_with("\\right") {
                    self.pos += "\\right".len();
                    self.parse_delim_token()
                } else {
                    String::new()
                };
                MathNode::Delim {
                    left,
                    right,
                    body: Box::new(body),
                }
            }
            "right" => MathNode::Text {
                text: self.parse_delim_token(),
                upright: true,
                large_op: false,
            },
            "begin" => self.parse_env(),
            "text" | "textrm" | "mathrm" | "operatorname" | "mathbf" | "boldsymbol" => {
                let text = self.read_braced_raw();
                MathNode::Text {
                    text,
                    upright: true,
                    large_op: false,
                }
            }
            "mathit" | "mathcal" | "mathbb" => {
                let text = self.read_braced_raw();
                MathNode::Text {
                    text,
                    upright: false,
                    large_op: false,
                }
            }
            "hat" | "widehat" => MathNode::Accent {
                kind: AccentKind::Hat,
                body: Box::new(self.parse_arg()),
            },
            "bar" => MathNode::Accent {
                kind: AccentKind::Bar,
                body: Box::new(self.parse_arg()),
            },
            "overline" => MathNode::Accent {
                kind: AccentKind::Overline,
                body: Box::new(self.parse_arg()),
            },
            "underline" => MathNode::Accent {
                kind: AccentKind::Underline,
                body: Box::new(self.parse_arg()),
            },
            "vec" | "overrightarrow" => MathNode::Accent {
                kind: AccentKind::Vec,
                body: Box::new(self.parse_arg()),
            },
            "tilde" | "widetilde" => MathNode::Accent {
                kind: AccentKind::Tilde,
                body: Box::new(self.parse_arg()),
            },
            "dot" => MathNode::Accent {
                kind: AccentKind::Dot,
                body: Box::new(self.parse_arg()),
            },
            "ddot" => MathNode::Accent {
                kind: AccentKind::Ddot,
                body: Box::new(self.parse_arg()),
            },
            other => super::symbols::symbol_node(other),
        }
    }

    fn parse_env(&mut self) -> MathNode {
        let env = self.read_braced_raw();
        let delim = match env.as_str() {
            "pmatrix" => MatrixDelim::Paren,
            "bmatrix" => MatrixDelim::Bracket,
            "Bmatrix" => MatrixDelim::Brace,
            "vmatrix" | "Vmatrix" => MatrixDelim::Bar,
            "cases" => MatrixDelim::Cases,
            _ => MatrixDelim::None,
        };
        let end_tag = format!("\\end{{{env}}}");
        let mut rows = Vec::new();
        let mut current_row = Vec::new();
        loop {
            let cell = self.parse_sequence(StopAt::EndEnv(&env));
            current_row.push(cell);
            if self.starts_with("&") {
                self.bump();
                continue;
            }
            if self.starts_with("\\\\") {
                self.pos += 2;
                rows.push(std::mem::take(&mut current_row));
                continue;
            }
            if !current_row.is_empty() {
                rows.push(current_row);
            }
            if self.starts_with(&end_tag) {
                self.pos += end_tag.len();
            }
            break;
        }
        MathNode::Matrix { delim, rows }
    }
}

fn simplify_row(mut nodes: Vec<MathNode>) -> MathNode {
    if nodes.len() == 1 {
        nodes.remove(0)
    } else {
        MathNode::Row(nodes)
    }
}
