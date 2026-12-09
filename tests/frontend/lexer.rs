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
fn handles_varied_whitespace_and_leading_zeros() {
    let compact = lex("fn main():int{0007+0000*3}").unwrap();
    let compact_kinds: Vec<TokenKind> = compact.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        compact_kinds,
        vec![
            TokenKind::Fn,
            TokenKind::Ident("main".to_string()),
            TokenKind::LParen,
            TokenKind::RParen,
            TokenKind::Colon,
            TokenKind::Ident("int".to_string()),
            TokenKind::LBrace,
            TokenKind::IntLit(7),
            TokenKind::Plus,
            TokenKind::IntLit(0),
            TokenKind::Star,
            TokenKind::IntLit(3),
            TokenKind::RBrace,
            TokenKind::Eof,
        ]
    );

    let spaced = lex("\r\n\tfn\tmain\x0C(\t)\r\n:\tint\t{\r\n\t1\t+\r\n\t2\r\n}\t\r\n").unwrap();
    let spaced_kinds: Vec<TokenKind> = spaced.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        spaced_kinds,
        vec![
            TokenKind::Fn,
            TokenKind::Ident("main".to_string()),
            TokenKind::LParen,
            TokenKind::RParen,
            TokenKind::Colon,
            TokenKind::Ident("int".to_string()),
            TokenKind::LBrace,
            TokenKind::IntLit(1),
            TokenKind::Plus,
            TokenKind::IntLit(2),
            TokenKind::RBrace,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_let_and_assignment_tokens() {
    let tokens = lex("fn main(): int {\n    let x: int = 10\n    x = x + 1\n    x\n}").unwrap();
    let kinds: Vec<TokenKind> = tokens.iter().map(|t| t.kind.clone()).collect();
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
            TokenKind::Let,
            TokenKind::Ident("x".to_string()),
            TokenKind::Colon,
            TokenKind::Ident("int".to_string()),
            TokenKind::Eq,
            TokenKind::IntLit(10),
            TokenKind::Ident("x".to_string()),
            TokenKind::Eq,
            TokenKind::Ident("x".to_string()),
            TokenKind::Plus,
            TokenKind::IntLit(1),
            TokenKind::Ident("x".to_string()),
            TokenKind::RBrace,
            TokenKind::Eof,
        ]
    );
    assert!(tokens[7].newline_before);
    assert!(!tokens[8].newline_before);
    assert!(tokens[13].newline_before);
    assert!(tokens[18].newline_before);
}

#[test]
fn lexes_compound_assignment_tokens_and_spacing() {
    let tokens = lex("x=1\nx+=2\nx-=3\nx*=4\nx/=5\nx%=6").unwrap();
    let kinds: Vec<TokenKind> = tokens.iter().map(|t| t.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Ident("x".to_string()),
            TokenKind::Eq,
            TokenKind::IntLit(1),
            TokenKind::Ident("x".to_string()),
            TokenKind::PlusEq,
            TokenKind::IntLit(2),
            TokenKind::Ident("x".to_string()),
            TokenKind::MinusEq,
            TokenKind::IntLit(3),
            TokenKind::Ident("x".to_string()),
            TokenKind::StarEq,
            TokenKind::IntLit(4),
            TokenKind::Ident("x".to_string()),
            TokenKind::SlashEq,
            TokenKind::IntLit(5),
            TokenKind::Ident("x".to_string()),
            TokenKind::PercentEq,
            TokenKind::IntLit(6),
            TokenKind::Eof,
        ]
    );
    // Compound operator spans are 2 bytes wide.
    assert_eq!(tokens[4].span.end - tokens[4].span.start, 2);
    assert_eq!(tokens[7].span.end - tokens[7].span.start, 2);
    assert_eq!(tokens[10].span.end - tokens[10].span.start, 2);
    assert_eq!(tokens[13].span.end - tokens[13].span.start, 2);
    assert_eq!(tokens[16].span.end - tokens[16].span.start, 2);

    // Space between operator and `=` must NOT form a compound operator.
    let split = lex("x + = 1").unwrap();
    let split_kinds: Vec<TokenKind> = split.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        split_kinds,
        vec![
            TokenKind::Ident("x".to_string()),
            TokenKind::Plus,
            TokenKind::Eq,
            TokenKind::IntLit(1),
            TokenKind::Eof,
        ]
    );

    // Compact unary RHS and `=+` / `=-` combinations.
    let compact = lex("x+=-5\nx=-5\nx=+5\nx+==5").unwrap();
    let compact_kinds: Vec<TokenKind> = compact.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        compact_kinds,
        vec![
            TokenKind::Ident("x".to_string()),
            TokenKind::PlusEq,
            TokenKind::Minus,
            TokenKind::IntLit(5),
            TokenKind::Ident("x".to_string()),
            TokenKind::Eq,
            TokenKind::Minus,
            TokenKind::IntLit(5),
            TokenKind::Ident("x".to_string()),
            TokenKind::Eq,
            TokenKind::Plus,
            TokenKind::IntLit(5),
            TokenKind::Ident("x".to_string()),
            TokenKind::PlusEq,
            TokenKind::Eq,
            TokenKind::IntLit(5),
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_commas_in_params_and_calls() {
    let tokens = lex("fn add(x: int, y: int) { add(x, y) }").unwrap();
    let kinds: Vec<TokenKind> = tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Fn,
            TokenKind::Ident("add".to_string()),
            TokenKind::LParen,
            TokenKind::Ident("x".to_string()),
            TokenKind::Colon,
            TokenKind::Ident("int".to_string()),
            TokenKind::Comma,
            TokenKind::Ident("y".to_string()),
            TokenKind::Colon,
            TokenKind::Ident("int".to_string()),
            TokenKind::RParen,
            TokenKind::LBrace,
            TokenKind::Ident("add".to_string()),
            TokenKind::LParen,
            TokenKind::Ident("x".to_string()),
            TokenKind::Comma,
            TokenKind::Ident("y".to_string()),
            TokenKind::RParen,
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

    for bad in ['^', '&', '|', '~', ';'] {
        let src = format!("fn main(): int {{ 1 {bad} 2 }}");
        let err = lex(&src).unwrap_err();
        assert!(
            err.message
                .contains(&format!("unexpected character `{bad}`")),
            "for `{bad}`, got: {}",
            err.message
        );
    }
}

#[test]
fn rejects_u64_overflowing_literal() {
    let err = lex("fn main(): int { 999999999999999999999999 }").unwrap_err();
    assert!(err.message.contains("out of range"), "got: {}", err.message);

    let u64_plus_one = lex("fn main(): int { 18446744073709551616 }").unwrap_err();
    assert!(
        u64_plus_one.message.contains("out of range"),
        "got: {}",
        u64_plus_one.message
    );
}

#[test]
fn handles_empty_unicode_and_crlf_inputs() {
    let empty = lex("").unwrap();
    assert_eq!(empty.len(), 1);
    assert_eq!(empty[0].kind, TokenKind::Eof);
    assert!(!empty[0].newline_before);

    let crlf = lex("a\r\nb").unwrap();
    assert!(!crlf[0].newline_before);
    assert!(crlf[1].newline_before);

    let utf8_err = lex("fn main() { 1 + 🚀 }").unwrap_err();
    assert!(
        utf8_err.message.contains("unexpected character `🚀`"),
        "got: {}",
        utf8_err.message
    );
    let formatted = utf8_err.format_with_source("test.brf", "fn main() { 1 + 🚀 }");
    assert!(formatted.contains("test.brf:1:17:"), "got: {formatted}");
}

#[test]
fn lexes_bool_literals_and_adjacent_idents() {
    let tokens = lex("fn is_valid(): bool { true false true_val false1 }").unwrap();
    let kinds: Vec<TokenKind> = tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Fn,
            TokenKind::Ident("is_valid".to_string()),
            TokenKind::LParen,
            TokenKind::RParen,
            TokenKind::Colon,
            TokenKind::Ident("bool".to_string()),
            TokenKind::LBrace,
            TokenKind::True,
            TokenKind::False,
            TokenKind::Ident("true_val".to_string()),
            TokenKind::Ident("false1".to_string()),
            TokenKind::RBrace,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_comparison_and_logical_operators() {
    let tokens = lex("!x == y != z < a <= b > c >= d && e || f").unwrap();
    let kinds: Vec<TokenKind> = tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Bang,
            TokenKind::Ident("x".to_string()),
            TokenKind::EqEq,
            TokenKind::Ident("y".to_string()),
            TokenKind::BangEq,
            TokenKind::Ident("z".to_string()),
            TokenKind::Lt,
            TokenKind::Ident("a".to_string()),
            TokenKind::LtEq,
            TokenKind::Ident("b".to_string()),
            TokenKind::Gt,
            TokenKind::Ident("c".to_string()),
            TokenKind::GtEq,
            TokenKind::Ident("d".to_string()),
            TokenKind::AndAnd,
            TokenKind::Ident("e".to_string()),
            TokenKind::OrOr,
            TokenKind::Ident("f".to_string()),
            TokenKind::Eof,
        ]
    );

    let compact = lex("!!a&&x!=-1||y>=0&&y<=100").unwrap();
    let compact_kinds: Vec<TokenKind> = compact.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        compact_kinds,
        vec![
            TokenKind::Bang,
            TokenKind::Bang,
            TokenKind::Ident("a".to_string()),
            TokenKind::AndAnd,
            TokenKind::Ident("x".to_string()),
            TokenKind::BangEq,
            TokenKind::Minus,
            TokenKind::IntLit(1),
            TokenKind::OrOr,
            TokenKind::Ident("y".to_string()),
            TokenKind::GtEq,
            TokenKind::IntLit(0),
            TokenKind::AndAnd,
            TokenKind::Ident("y".to_string()),
            TokenKind::LtEq,
            TokenKind::IntLit(100),
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_if_else_keywords_and_adjacent_idents() {
    let tokens = lex("if true { 1 } else if false { 2 } else { if_x + else_y }").unwrap();
    let kinds: Vec<TokenKind> = tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::If,
            TokenKind::True,
            TokenKind::LBrace,
            TokenKind::IntLit(1),
            TokenKind::RBrace,
            TokenKind::Else,
            TokenKind::If,
            TokenKind::False,
            TokenKind::LBrace,
            TokenKind::IntLit(2),
            TokenKind::RBrace,
            TokenKind::Else,
            TokenKind::LBrace,
            TokenKind::Ident("if_x".to_string()),
            TokenKind::Plus,
            TokenKind::Ident("else_y".to_string()),
            TokenKind::RBrace,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_loop_keywords_and_range_operators() {
    let tokens =
        lex("for i: int in 0..10 { for j: int in 0..=5 { break cont ret } } format in_x breaker continue return").unwrap();
    let kinds: Vec<TokenKind> = tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::For,
            TokenKind::Ident("i".to_string()),
            TokenKind::Colon,
            TokenKind::Ident("int".to_string()),
            TokenKind::In,
            TokenKind::IntLit(0),
            TokenKind::DotDot,
            TokenKind::IntLit(10),
            TokenKind::LBrace,
            TokenKind::For,
            TokenKind::Ident("j".to_string()),
            TokenKind::Colon,
            TokenKind::Ident("int".to_string()),
            TokenKind::In,
            TokenKind::IntLit(0),
            TokenKind::DotDotEq,
            TokenKind::IntLit(5),
            TokenKind::LBrace,
            TokenKind::Break,
            TokenKind::Cont,
            TokenKind::Ret,
            TokenKind::RBrace,
            TokenKind::RBrace,
            TokenKind::Ident("format".to_string()),
            TokenKind::Ident("in_x".to_string()),
            TokenKind::Ident("breaker".to_string()),
            TokenKind::Ident("continue".to_string()),
            TokenKind::Ident("return".to_string()),
            TokenKind::Eof,
        ]
    );

    let single_dot = lex("0.10").unwrap_err();
    assert!(
        single_dot.message.contains("unexpected character `.`"),
        "got: {}",
        single_dot.message
    );
}
