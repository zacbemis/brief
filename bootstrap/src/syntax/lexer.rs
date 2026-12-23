use crate::diag::{CompileError, FileId, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Mod,
    Use,
    As,
    Extern,
    Fn,
    Type,
    Let,
    Const,
    Pub,
    Priv,
    Ref,
    Null,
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
    FloatLit(String),
    CharLit(char),
    StrLit(String),
    Colon,
    Comma,
    Dot,
    At,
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
    Amp,
    Pipe,
    Caret,
    Tilde,
    Shl,
    Shr,
    AmpEq,
    PipeEq,
    CaretEq,
    ShlEq,
    ShrEq,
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
    lex_file(FileId::ROOT, source)
}

pub fn lex_file(file: FileId, source: &str) -> Result<Vec<Token>, CompileError> {
    if source.len() > u32::MAX as usize {
        return Err(CompileError::without_span(
            "source file exceeds maximum supported size (4 GiB)",
        ));
    }
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut pos = 0;
    let mut saw_newline = false;
    let span = |start, end| Span::in_file(file, start, end);

    while pos < bytes.len() {
        let ch = bytes[pos];

        if ch.is_ascii_whitespace() {
            if ch == b'\n' {
                saw_newline = true;
            }
            pos += 1;
            continue;
        }

        if ch == b'/' && bytes.get(pos + 1) == Some(&b'/') {
            pos += 2;
            while pos < bytes.len() && bytes[pos] != b'\n' {
                pos += 1;
            }
            continue;
        }

        if ch == b'.' && bytes.get(pos + 1) == Some(&b'.') {
            if bytes.get(pos + 2) == Some(&b'=') {
                tokens.push(Token {
                    kind: TokenKind::DotDotEq,
                    span: span(pos, pos + 3),
                    newline_before: saw_newline,
                });
                saw_newline = false;
                pos += 3;
            } else {
                tokens.push(Token {
                    kind: TokenKind::DotDot,
                    span: span(pos, pos + 2),
                    newline_before: saw_newline,
                });
                saw_newline = false;
                pos += 2;
            }
            continue;
        }

        let multi = match (ch, bytes.get(pos + 1), bytes.get(pos + 2)) {
            (b'<', Some(b'<'), Some(b'=')) => Some((TokenKind::ShlEq, 3)),
            (b'>', Some(b'>'), Some(b'=')) => Some((TokenKind::ShrEq, 3)),
            (b'<', Some(b'<'), _) => Some((TokenKind::Shl, 2)),
            (b'>', Some(b'>'), _) => Some((TokenKind::Shr, 2)),
            (b'+', Some(b'='), _) => Some((TokenKind::PlusEq, 2)),
            (b'-', Some(b'='), _) => Some((TokenKind::MinusEq, 2)),
            (b'*', Some(b'='), _) => Some((TokenKind::StarEq, 2)),
            (b'/', Some(b'='), _) => Some((TokenKind::SlashEq, 2)),
            (b'%', Some(b'='), _) => Some((TokenKind::PercentEq, 2)),
            (b'=', Some(b'='), _) => Some((TokenKind::EqEq, 2)),
            (b'!', Some(b'='), _) => Some((TokenKind::BangEq, 2)),
            (b'<', Some(b'='), _) => Some((TokenKind::LtEq, 2)),
            (b'>', Some(b'='), _) => Some((TokenKind::GtEq, 2)),
            (b'&', Some(b'='), _) => Some((TokenKind::AmpEq, 2)),
            (b'|', Some(b'='), _) => Some((TokenKind::PipeEq, 2)),
            (b'^', Some(b'='), _) => Some((TokenKind::CaretEq, 2)),
            (b'&', Some(b'&'), _) => Some((TokenKind::AndAnd, 2)),
            (b'|', Some(b'|'), _) => Some((TokenKind::OrOr, 2)),
            _ => None,
        };

        if let Some((kind, width)) = multi {
            tokens.push(Token {
                kind,
                span: span(pos, pos + width),
                newline_before: saw_newline,
            });
            saw_newline = false;
            pos += width;
            continue;
        }

        let single = match ch {
            b':' => Some(TokenKind::Colon),
            b',' => Some(TokenKind::Comma),
            b'.' => Some(TokenKind::Dot),
            b'@' => Some(TokenKind::At),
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
            b'&' => Some(TokenKind::Amp),
            b'|' => Some(TokenKind::Pipe),
            b'^' => Some(TokenKind::Caret),
            b'~' => Some(TokenKind::Tilde),
            _ => None,
        };

        if let Some(kind) = single {
            tokens.push(Token {
                kind,
                span: span(pos, pos + 1),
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
                    "mod" => TokenKind::Mod,
                    "use" => TokenKind::Use,
                    "as" => TokenKind::As,
                    "extern" => TokenKind::Extern,
                    "fn" => TokenKind::Fn,
                    "type" => TokenKind::Type,
                    "let" => TokenKind::Let,
                    "const" => TokenKind::Const,
                    "pub" => TokenKind::Pub,
                    "priv" => TokenKind::Priv,
                    "ref" => TokenKind::Ref,
                    "null" => TokenKind::Null,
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
                    span: span(start, pos),
                    newline_before: saw_newline,
                });
                saw_newline = false;
            }
            b'0'..=b'9' => {
                let start = pos;
                while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                    pos += 1;
                }
                let mut is_float = false;
                if bytes.get(pos) == Some(&b'.')
                    && bytes.get(pos + 1).is_some_and(u8::is_ascii_digit)
                {
                    is_float = true;
                    pos += 1;
                    while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                        pos += 1;
                    }
                }
                if matches!(bytes.get(pos), Some(b'e' | b'E')) {
                    is_float = true;
                    pos += 1;
                    if matches!(bytes.get(pos), Some(b'+' | b'-')) {
                        pos += 1;
                    }
                    let exp_start = pos;
                    while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                        pos += 1;
                    }
                    if pos == exp_start {
                        return Err(CompileError::new(
                            format!("invalid float literal `{}`", &source[start..pos]),
                            span(start, pos),
                        ));
                    }
                }

                let text = &source[start..pos];
                let kind = if is_float {
                    TokenKind::FloatLit(text.to_string())
                } else {
                    let value = text.parse::<u64>().map_err(|_| {
                        CompileError::new(
                            format!("integer literal `{text}` out of range"),
                            span(start, pos),
                        )
                    })?;
                    TokenKind::IntLit(value)
                };
                tokens.push(Token {
                    kind,
                    span: span(start, pos),
                    newline_before: saw_newline,
                });
                saw_newline = false;
            }
            b'\'' => {
                let start = pos;
                pos += 1;
                if pos >= bytes.len() || bytes[pos] == b'\n' || bytes[pos] == b'\r' {
                    return Err(CompileError::new(
                        "unterminated character literal",
                        span(start, pos),
                    ));
                }
                if bytes[pos] == b'\'' {
                    return Err(CompileError::new(
                        "empty character literal",
                        span(start, pos + 1),
                    ));
                }
                let ch_val = if bytes[pos] == b'\\' {
                    lex_escape(file, source, &mut pos, start)?
                } else {
                    let c = source[pos..].chars().next().unwrap();
                    pos += c.len_utf8();
                    c
                };
                if bytes.get(pos) != Some(&b'\'') {
                    return Err(CompileError::new(
                        "unterminated character literal",
                        span(start, pos.min(bytes.len())),
                    ));
                }
                pos += 1;
                tokens.push(Token {
                    kind: TokenKind::CharLit(ch_val),
                    span: span(start, pos),
                    newline_before: saw_newline,
                });
                saw_newline = false;
            }
            b'"' => {
                let start = pos;
                pos += 1;
                let mut value = String::new();
                let mut closed = false;
                while pos < bytes.len() {
                    let b = bytes[pos];
                    if b == b'"' {
                        pos += 1;
                        closed = true;
                        break;
                    }
                    if b == b'\n' || b == b'\r' {
                        return Err(CompileError::new(
                            "unterminated string literal",
                            span(start, pos),
                        ));
                    }
                    if b == b'\\' {
                        let escaped = lex_escape(file, source, &mut pos, start)?;
                        value.push(escaped);
                    } else {
                        let c = source[pos..].chars().next().unwrap();
                        pos += c.len_utf8();
                        value.push(c);
                    }
                }
                if !closed {
                    return Err(CompileError::new(
                        "unterminated string literal",
                        span(start, pos),
                    ));
                }
                tokens.push(Token {
                    kind: TokenKind::StrLit(value),
                    span: span(start, pos),
                    newline_before: saw_newline,
                });
                saw_newline = false;
            }
            _ => {
                let bad = source[pos..].chars().next().unwrap();
                let end = pos + bad.len_utf8();
                return Err(CompileError::new(
                    format!("unexpected character `{bad}`"),
                    span(pos, end),
                ));
            }
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: span(bytes.len(), bytes.len()),
        newline_before: saw_newline,
    });

    Ok(tokens)
}

fn lex_escape(
    file: FileId,
    source: &str,
    pos: &mut usize,
    lit_start: usize,
) -> Result<char, CompileError> {
    let bytes = source.as_bytes();
    let esc_start = *pos;
    let span = |start, end| Span::in_file(file, start, end);
    *pos += 1; // consume '\'
    let Some(&esc) = bytes.get(*pos) else {
        return Err(CompileError::new(
            "unterminated escape sequence",
            span(lit_start, *pos),
        ));
    };
    *pos += 1;
    match esc {
        b'n' => Ok('\n'),
        b'r' => Ok('\r'),
        b't' => Ok('\t'),
        b'\\' => Ok('\\'),
        b'\'' => Ok('\''),
        b'"' => Ok('"'),
        b'0' => Ok('\0'),
        b'x' => {
            if *pos + 2 > bytes.len() {
                return Err(CompileError::new(
                    "incomplete hex escape sequence",
                    span(esc_start, bytes.len()),
                ));
            }
            if !bytes[*pos].is_ascii_hexdigit() || !bytes[*pos + 1].is_ascii_hexdigit() {
                let mut end = *pos;
                for _ in 0..2 {
                    if let Some(c) = source[end..].chars().next() {
                        end += c.len_utf8();
                    }
                }
                return Err(CompileError::new(
                    format!("invalid hex escape `\\x{}`", &source[*pos..end]),
                    span(esc_start, end),
                ));
            }
            let hex = &source[*pos..*pos + 2];
            let val = u8::from_str_radix(hex, 16).expect("validated ASCII hex digits");
            if val > 0x7F {
                return Err(CompileError::new(
                    format!("hex escape `\\x{hex}` out of ASCII range (0x00..=0x7F)"),
                    span(esc_start, *pos + 2),
                ));
            }
            *pos += 2;
            Ok(char::from(val))
        }
        b'u' => {
            if bytes.get(*pos) != Some(&b'{') {
                return Err(CompileError::new(
                    "expected `{` after `\\u`",
                    span(esc_start, (*pos + 1).min(bytes.len())),
                ));
            }
            *pos += 1;
            let hex_start = *pos;
            while *pos < bytes.len() && bytes[*pos] != b'}' {
                *pos += 1;
            }
            if bytes.get(*pos) != Some(&b'}') {
                return Err(CompileError::new(
                    "unterminated unicode escape sequence",
                    span(esc_start, *pos),
                ));
            }
            let hex = &source[hex_start..*pos];
            *pos += 1; // consume '}'
            if hex.is_empty() || hex.len() > 6 {
                return Err(CompileError::new(
                    format!("invalid unicode escape `\\u{{{hex}}}`"),
                    span(esc_start, *pos),
                ));
            }
            let code = u32::from_str_radix(hex, 16).map_err(|_| {
                CompileError::new(
                    format!("invalid unicode escape `\\u{{{hex}}}`"),
                    span(esc_start, *pos),
                )
            })?;
            char::from_u32(code).ok_or_else(|| {
                CompileError::new(
                    format!("invalid unicode scalar value `\\u{{{hex}}}`"),
                    span(esc_start, *pos),
                )
            })
        }
        _ => {
            let bad = source[esc_start + 1..].chars().next().unwrap();
            let end = esc_start + 1 + bad.len_utf8();
            Err(CompileError::new(
                format!("unknown escape sequence `\\{bad}`"),
                span(esc_start, end),
            ))
        }
    }
}
