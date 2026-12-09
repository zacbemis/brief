use crate::common::{CompileError, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Fn,
    Let,
    If,
    Else,
    For,
    In,
    Break,
    Cont,
    Ret,
    True,
    False,
    Ident(String),
    IntLit(u64),
    Colon,
    Comma,
    Eq,
    DotDot,
    DotDotEq,
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    Bang,
    EqEq,
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    AndAnd,
    OrOr,
    Eof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub newline_before: bool,
}

pub fn lex(source: &str) -> Result<Vec<Token>, CompileError> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut pos = 0;
    let mut saw_newline = false;

    while pos < bytes.len() {
        let ch = bytes[pos];

        if ch.is_ascii_whitespace() {
            if ch == b'\n' {
                saw_newline = true;
            }
            pos += 1;
            continue;
        }

        if ch == b'.' && bytes.get(pos + 1) == Some(&b'.') {
            if bytes.get(pos + 2) == Some(&b'=') {
                tokens.push(Token {
                    kind: TokenKind::DotDotEq,
                    span: Span::new(pos, pos + 3),
                    newline_before: saw_newline,
                });
                saw_newline = false;
                pos += 3;
            } else {
                tokens.push(Token {
                    kind: TokenKind::DotDot,
                    span: Span::new(pos, pos + 2),
                    newline_before: saw_newline,
                });
                saw_newline = false;
                pos += 2;
            }
            continue;
        }

        let next = bytes.get(pos + 1).copied();
        let double = match (ch, next) {
            (b'+', Some(b'=')) => Some(TokenKind::PlusEq),
            (b'-', Some(b'=')) => Some(TokenKind::MinusEq),
            (b'*', Some(b'=')) => Some(TokenKind::StarEq),
            (b'/', Some(b'=')) => Some(TokenKind::SlashEq),
            (b'%', Some(b'=')) => Some(TokenKind::PercentEq),
            (b'=', Some(b'=')) => Some(TokenKind::EqEq),
            (b'!', Some(b'=')) => Some(TokenKind::BangEq),
            (b'<', Some(b'=')) => Some(TokenKind::LtEq),
            (b'>', Some(b'=')) => Some(TokenKind::GtEq),
            (b'&', Some(b'&')) => Some(TokenKind::AndAnd),
            (b'|', Some(b'|')) => Some(TokenKind::OrOr),
            _ => None,
        };

        if let Some(kind) = double {
            tokens.push(Token {
                kind,
                span: Span::new(pos, pos + 2),
                newline_before: saw_newline,
            });
            saw_newline = false;
            pos += 2;
            continue;
        }

        let single = match ch {
            b':' => Some(TokenKind::Colon),
            b',' => Some(TokenKind::Comma),
            b'=' => Some(TokenKind::Eq),
            b'{' => Some(TokenKind::LBrace),
            b'}' => Some(TokenKind::RBrace),
            b'(' => Some(TokenKind::LParen),
            b')' => Some(TokenKind::RParen),
            b'[' => Some(TokenKind::LBracket),
            b']' => Some(TokenKind::RBracket),
            b'+' => Some(TokenKind::Plus),
            b'-' => Some(TokenKind::Minus),
            b'*' => Some(TokenKind::Star),
            b'/' => Some(TokenKind::Slash),
            b'%' => Some(TokenKind::Percent),
            b'!' => Some(TokenKind::Bang),
            b'<' => Some(TokenKind::Lt),
            b'>' => Some(TokenKind::Gt),
            _ => None,
        };

        if let Some(kind) = single {
            tokens.push(Token {
                kind,
                span: Span::new(pos, pos + 1),
                newline_before: saw_newline,
            });
            saw_newline = false;
            pos += 1;
            continue;
        }

        match ch {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = pos;
                while pos < bytes.len()
                    && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_')
                {
                    pos += 1;
                }
                let text = &source[start..pos];
                let kind = match text {
                    "fn" => TokenKind::Fn,
                    "let" => TokenKind::Let,
                    "if" => TokenKind::If,
                    "else" => TokenKind::Else,
                    "for" => TokenKind::For,
                    "in" => TokenKind::In,
                    "break" => TokenKind::Break,
                    "cont" => TokenKind::Cont,
                    "ret" => TokenKind::Ret,
                    "true" => TokenKind::True,
                    "false" => TokenKind::False,
                    _ => TokenKind::Ident(text.to_string()),
                };
                tokens.push(Token {
                    kind,
                    span: Span::new(start, pos),
                    newline_before: saw_newline,
                });
                saw_newline = false;
            }
            b'0'..=b'9' => {
                let start = pos;
                while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                    pos += 1;
                }
                let text = &source[start..pos];
                let value = text.parse::<u64>().map_err(|_| {
                    CompileError::new(
                        format!("integer literal `{text}` out of range"),
                        Span::new(start, pos),
                    )
                })?;
                tokens.push(Token {
                    kind: TokenKind::IntLit(value),
                    span: Span::new(start, pos),
                    newline_before: saw_newline,
                });
                saw_newline = false;
            }
            _ => {
                let bad = source[pos..].chars().next().unwrap();
                let end = pos + bad.len_utf8();
                return Err(CompileError::new(
                    format!("unexpected character `{bad}`"),
                    Span::new(pos, end),
                ));
            }
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(bytes.len(), bytes.len()),
        newline_before: saw_newline,
    });

    Ok(tokens)
}
