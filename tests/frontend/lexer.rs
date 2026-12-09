use brief::frontend::lexer::{TokenKind, lex};

#[test]
fn lexes_function_and_arithmetic_tokens() {
    let tokens = lex("fn main(): int { (1 + 2) * 3 - 4 / 5 % 6 }").unwrap();
    let kinds: Vec<TokenKind> = tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Fn,
            TokenKind::Ident("main".to_string()),
            TokenKind::LParen,
            TokenKind::RParen,
            TokenKind::Colon,
            TokenKind::Ident("int".to_string()),
            TokenKind::LBrace,
            TokenKind::LParen,
            TokenKind::IntLit(1),
            TokenKind::Plus,
            TokenKind::IntLit(2),
            TokenKind::RParen,
            TokenKind::Star,
            TokenKind::IntLit(3),
            TokenKind::Minus,
            TokenKind::IntLit(4),
            TokenKind::Slash,
            TokenKind::IntLit(5),
            TokenKind::Percent,
            TokenKind::IntLit(6),
            TokenKind::RBrace,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn rejects_unexpected_character() {
    let source = "fn main(): int { 1 @ 2 }";
    let err = lex(source).unwrap_err();
    let formatted = err.format_with_source("test.brf", source);
    assert!(formatted.contains("test.brf:1:20:"), "got: {formatted}");
    assert!(
        formatted.contains("unexpected character `@`"),
        "got: {formatted}"
    );
}

#[test]
fn rejects_u64_overflowing_literal() {
    let err = lex("fn main(): int { 999999999999999999999999 }").unwrap_err();
    assert!(err.message.contains("out of range"), "got: {}", err.message);
}
