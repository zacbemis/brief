use crate::common::{CompileError, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Fn,
    Ident(String),
    IntLit(i32),
    Colon,
    LBrace,
    RBrace,
    Eof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub fn lex(source: &str) -> Result<Vec<Token>, CompileError> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut pos = 0;

    while pos < bytes.len() {
        let ch = bytes[pos];

        if ch.is_ascii_whitespace() {
            pos += 1;
            continue;
        }

        match ch {
            b':' => {
                tokens.push(Token {
                    kind: TokenKind::Colon,
                    span: Span::new(pos, pos + 1),
                });
                pos += 1;
            }
            b'{' => {
                tokens.push(Token {
                    kind: TokenKind::LBrace,
                    span: Span::new(pos, pos + 1),
                });
                pos += 1;
            }
            b'}' => {
                tokens.push(Token {
                    kind: TokenKind::RBrace,
                    span: Span::new(pos, pos + 1),
                });
                pos += 1;
            }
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
                    _ => TokenKind::Ident(text.to_string()),
                };
                tokens.push(Token {
                    kind,
                    span: Span::new(start, pos),
                });
            }
            b'0'..=b'9' => {
                let start = pos;
                while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                    pos += 1;
                }
                let text = &source[start..pos];
                let value = text.parse::<i32>().map_err(|_| {
                    CompileError::new(
                        format!("integer literal `{text}` out of range for `int`"),
                        Span::new(start, pos),
                    )
                })?;
                tokens.push(Token {
                    kind: TokenKind::IntLit(value),
                    span: Span::new(start, pos),
                });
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
    });

    Ok(tokens)
}
