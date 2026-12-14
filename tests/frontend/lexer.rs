use brief::syntax::lexer::{TokenKind, lex};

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
fn lexes_bitwise_operators_and_longest_assignments() {
    use TokenKind::*;

    let source = "& && &= | || |= ^ ^= ~ < <= << <<= > >= >> >>= < < =";
    let tokens = lex(source).unwrap();
    let spellings: Vec<_> = tokens[..tokens.len() - 1]
        .iter()
        .map(|token| &source[token.span.start as usize..token.span.end as usize])
        .collect();
    assert_eq!(
        spellings,
        source.split_ascii_whitespace().collect::<Vec<_>>()
    );
    assert_eq!(
        tokens
            .into_iter()
            .map(|token| token.kind)
            .collect::<Vec<_>>(),
        [
            Amp, AndAnd, AmpEq, Pipe, OrOr, PipeEq, Caret, CaretEq, Tilde, Lt, LtEq, Shl, ShlEq,
            Gt, GtEq, Shr, ShrEq, Lt, Lt, Eq, Eof
        ],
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
    let source = "fn main(): int { 1 $ 2 }";
    let err = lex(source).unwrap_err();
    let formatted = err.format_with_source("test.brf", source);
    assert!(formatted.contains("test.brf:1:20:"), "got: {formatted}");
    assert!(
        formatted.contains("unexpected character `$`"),
        "got: {formatted}"
    );

    for bad in ['#', '?', ';'] {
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
fn distinguishes_contract_separator_from_logical_and() {
    let tokens = lex("& &&").unwrap();
    assert_eq!(tokens[0].kind, TokenKind::Amp);
    assert_eq!(tokens[1].kind, TokenKind::AndAnd);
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
    let tokens = lex("fn is_valid(): bln { true false true_val false1 }").unwrap();
    let kinds: Vec<TokenKind> = tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Fn,
            TokenKind::Ident("is_valid".to_string()),
            TokenKind::LParen,
            TokenKind::RParen,
            TokenKind::Colon,
            TokenKind::Ident("bln".to_string()),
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

    let dot_tokens: Vec<TokenKind> = lex("type Point a.b p.x..p.y p.x..=p.y typedef")
        .unwrap()
        .into_iter()
        .map(|t| t.kind)
        .collect();
    assert_eq!(
        dot_tokens,
        vec![
            TokenKind::Type,
            TokenKind::Ident("Point".to_string()),
            TokenKind::Ident("a".to_string()),
            TokenKind::Dot,
            TokenKind::Ident("b".to_string()),
            TokenKind::Ident("p".to_string()),
            TokenKind::Dot,
            TokenKind::Ident("x".to_string()),
            TokenKind::DotDot,
            TokenKind::Ident("p".to_string()),
            TokenKind::Dot,
            TokenKind::Ident("y".to_string()),
            TokenKind::Ident("p".to_string()),
            TokenKind::Dot,
            TokenKind::Ident("x".to_string()),
            TokenKind::DotDotEq,
            TokenKind::Ident("p".to_string()),
            TokenKind::Dot,
            TokenKind::Ident("y".to_string()),
            TokenKind::Ident("typedef".to_string()),
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_float_char_and_string_literals() {
    let tokens = lex(
        "0.0 3.14 1e5 1E-5 2.5e+10 00.5 00e0 1.5+2.5 1e-5+2e+5 0..10 0..=10 18446744073709551615 'a' '\\n' '\\r' '\\t' '\\\\' '\\'' '\\\"' '\"' '\\0' '\\x00' '\\x41' '\\x7F' '\\u{0}' '\\u{000041}' '\\u{D7FF}' '\\u{E000}' '\\u{10FFFF}' '\\u{1F600}' 'é' '🚀' \"\" \"\\\\\" \"a\\\\\" \"\\\"'\" \"hello\\n\\t\\0\\x41\\u{1F600}café\" 'a'=='a' \"\"==\"\"",
    )
    .unwrap();
    let kinds: Vec<TokenKind> = tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::FloatLit("0.0".to_string()),
            TokenKind::FloatLit("3.14".to_string()),
            TokenKind::FloatLit("1e5".to_string()),
            TokenKind::FloatLit("1E-5".to_string()),
            TokenKind::FloatLit("2.5e+10".to_string()),
            TokenKind::FloatLit("00.5".to_string()),
            TokenKind::FloatLit("00e0".to_string()),
            TokenKind::FloatLit("1.5".to_string()),
            TokenKind::Plus,
            TokenKind::FloatLit("2.5".to_string()),
            TokenKind::FloatLit("1e-5".to_string()),
            TokenKind::Plus,
            TokenKind::FloatLit("2e+5".to_string()),
            TokenKind::IntLit(0),
            TokenKind::DotDot,
            TokenKind::IntLit(10),
            TokenKind::IntLit(0),
            TokenKind::DotDotEq,
            TokenKind::IntLit(10),
            TokenKind::IntLit(u64::MAX),
            TokenKind::CharLit('a'),
            TokenKind::CharLit('\n'),
            TokenKind::CharLit('\r'),
            TokenKind::CharLit('\t'),
            TokenKind::CharLit('\\'),
            TokenKind::CharLit('\''),
            TokenKind::CharLit('"'),
            TokenKind::CharLit('"'),
            TokenKind::CharLit('\0'),
            TokenKind::CharLit('\0'),
            TokenKind::CharLit('A'),
            TokenKind::CharLit('\x7f'),
            TokenKind::CharLit('\0'),
            TokenKind::CharLit('A'),
            TokenKind::CharLit('\u{D7FF}'),
            TokenKind::CharLit('\u{E000}'),
            TokenKind::CharLit('\u{10FFFF}'),
            TokenKind::CharLit('😀'),
            TokenKind::CharLit('é'),
            TokenKind::CharLit('🚀'),
            TokenKind::StrLit(String::new()),
            TokenKind::StrLit("\\".to_string()),
            TokenKind::StrLit("a\\".to_string()),
            TokenKind::StrLit("\"'".to_string()),
            TokenKind::StrLit("hello\n\t\0A😀café".to_string()),
            TokenKind::CharLit('a'),
            TokenKind::EqEq,
            TokenKind::CharLit('a'),
            TokenKind::StrLit(String::new()),
            TokenKind::EqEq,
            TokenKind::StrLit(String::new()),
            TokenKind::Eof,
        ]
    );
}

#[test]
fn rejects_malformed_float_char_and_string_literals() {
    for (name, src, expected) in [
        ("missing_exp_digits", "1e", "invalid float literal"),
        ("missing_exp_digits_sign", "1.5e+", "invalid float literal"),
        ("u64_max_plus_one", "18446744073709551616", "out of range"),
        ("empty_char", "''", "empty character literal"),
        ("unterminated_char", "'a", "unterminated character literal"),
        (
            "unterminated_char_escape_eof",
            "'\\",
            "unterminated escape sequence",
        ),
        ("newline_in_char", "'\n'", "unterminated character literal"),
        ("crlf_in_char", "'\r\n'", "unterminated character literal"),
        ("multi_char", "'ab'", "unterminated character literal"),
        ("unknown_escape", "'\\q'", "unknown escape sequence"),
        ("incomplete_hex", "'\\x4'", "invalid hex escape"),
        ("short_hex_eof", "'\\x4", "incomplete hex escape"),
        ("invalid_hex", "'\\xZZ'", "invalid hex escape"),
        ("utf8_in_hex", "'\\x1é'", "invalid hex escape"),
        ("non_ascii_hex_80", "'\\x80'", "out of ASCII range"),
        ("non_ascii_hex_ff", "'\\xFF'", "out of ASCII range"),
        ("unicode_no_brace", "'\\u41'", "expected `{` after `\\u`"),
        (
            "unicode_unterminated",
            "'\\u{41",
            "unterminated unicode escape",
        ),
        ("unicode_empty", "'\\u{}'", "invalid unicode escape"),
        (
            "unicode_too_long",
            "'\\u{0000041}'",
            "invalid unicode escape",
        ),
        (
            "unicode_surrogate_low",
            "'\\u{D800}'",
            "invalid unicode scalar value",
        ),
        (
            "unicode_surrogate_high",
            "'\\u{DFFF}'",
            "invalid unicode scalar value",
        ),
        (
            "unicode_too_large",
            "'\\u{110000}'",
            "invalid unicode scalar value",
        ),
        ("unterminated_str", "\"abc", "unterminated string literal"),
        (
            "unterminated_str_escape_eof",
            "\"\\",
            "unterminated escape sequence",
        ),
        ("newline_in_str", "\"a\nb\"", "unterminated string literal"),
        ("crlf_in_str", "\"a\r\nb\"", "unterminated string literal"),
        ("bad_escape_in_str", "\"\\z\"", "unknown escape sequence"),
    ] {
        let err = lex(src).unwrap_err();
        assert!(
            err.message.contains(expected),
            "case `{name}`: expected `{expected}`, got: {}",
            err.message
        );
    }
}

#[test]
fn lexes_line_comments_ref_and_null() {
    let tokens = lex(
        "// leading comment\nref a: int = null // trailing\r\n// middle\nlet reference: int = 1 // eof comment",
    )
    .unwrap();
    let kinds: Vec<TokenKind> = tokens.iter().map(|t| t.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Ref,
            TokenKind::Ident("a".to_string()),
            TokenKind::Colon,
            TokenKind::Ident("int".to_string()),
            TokenKind::Eq,
            TokenKind::Null,
            TokenKind::Let,
            TokenKind::Ident("reference".to_string()),
            TokenKind::Colon,
            TokenKind::Ident("int".to_string()),
            TokenKind::Eq,
            TokenKind::IntLit(1),
            TokenKind::Eof,
        ]
    );
    // Comment before `ref` and between `null` and `let` preserve newline_before.
    assert!(tokens[0].newline_before);
    assert!(tokens[6].newline_before);
    assert!(!tokens[1].newline_before);

    // `//` does not break `/` or `/=`; `extern` and `mod` are keywords while `external` and `module` are idents.
    let div_tokens: Vec<TokenKind> = lex("a / b\na /= 2\nnullable adr extern external mod module")
        .unwrap()
        .into_iter()
        .map(|t| t.kind)
        .collect();
    assert_eq!(
        div_tokens,
        vec![
            TokenKind::Ident("a".to_string()),
            TokenKind::Slash,
            TokenKind::Ident("b".to_string()),
            TokenKind::Ident("a".to_string()),
            TokenKind::SlashEq,
            TokenKind::IntLit(2),
            TokenKind::Ident("nullable".to_string()),
            TokenKind::Ident("adr".to_string()),
            TokenKind::Extern,
            TokenKind::Ident("external".to_string()),
            TokenKind::Mod,
            TokenKind::Ident("module".to_string()),
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_line_comment_edge_cases() {
    // `//` inside string literals must not start a comment; quotes, escapes, unicode,
    // and `/*` inside comments must be ignored cleanly.
    let src = "\
let url: Str = \"http://example.com//path\" // \" ' \\ 🚀 /* */
/// doc-style
//// quadruple
//
let x: int = 1 // trailing comment\r\n+ 2 // eof no newline";
    let tokens = lex(src).unwrap();
    let kinds: Vec<TokenKind> = tokens.iter().map(|t| t.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Let,
            TokenKind::Ident("url".to_string()),
            TokenKind::Colon,
            TokenKind::Ident("Str".to_string()),
            TokenKind::Eq,
            TokenKind::StrLit("http://example.com//path".to_string()),
            TokenKind::Let,
            TokenKind::Ident("x".to_string()),
            TokenKind::Colon,
            TokenKind::Ident("int".to_string()),
            TokenKind::Eq,
            TokenKind::IntLit(1),
            TokenKind::Plus,
            TokenKind::IntLit(2),
            TokenKind::Eof,
        ]
    );
    // Comment + CRLF before `+` preserves `newline_before` for statement boundaries.
    assert!(tokens[6].newline_before);
    assert!(tokens[12].newline_before);

    // Newline-sensitive constructs keep `newline_before` across comments.
    let nl_tokens =
        lex("ret // bare ret\n5\nPoint[\n1 // x\n-2 // y\n]\na // comment\n= 5").unwrap();
    let ret_val_idx = nl_tokens
        .iter()
        .position(|t| t.kind == TokenKind::IntLit(5))
        .unwrap();
    assert!(nl_tokens[ret_val_idx].newline_before);
    let minus_idx = nl_tokens
        .iter()
        .position(|t| t.kind == TokenKind::Minus)
        .unwrap();
    assert!(nl_tokens[minus_idx].newline_before);
    let eq_idx = nl_tokens
        .iter()
        .position(|t| t.kind == TokenKind::Eq)
        .unwrap();
    assert!(nl_tokens[eq_idx].newline_before);
}

#[test]
fn lexes_at_builtin_tokens() {
    let tokens: Vec<TokenKind> = lex("@size(int)\n@trap() @cast(Point.t, p.adr)")
        .unwrap()
        .into_iter()
        .map(|t| t.kind)
        .collect();
    assert_eq!(
        tokens,
        vec![
            TokenKind::At,
            TokenKind::Ident("size".to_string()),
            TokenKind::LParen,
            TokenKind::Ident("int".to_string()),
            TokenKind::RParen,
            TokenKind::At,
            TokenKind::Ident("trap".to_string()),
            TokenKind::LParen,
            TokenKind::RParen,
            TokenKind::At,
            TokenKind::Ident("cast".to_string()),
            TokenKind::LParen,
            TokenKind::Ident("Point".to_string()),
            TokenKind::Dot,
            TokenKind::Ident("t".to_string()),
            TokenKind::Comma,
            TokenKind::Ident("p".to_string()),
            TokenKind::Dot,
            TokenKind::Ident("adr".to_string()),
            TokenKind::RParen,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_use_and_as_keywords() {
    let tokens: Vec<TokenKind> = lex("use std.memory as mem\nuse a.b.NestedModule as D")
        .unwrap()
        .into_iter()
        .map(|t| t.kind)
        .collect();
    assert_eq!(
        tokens,
        vec![
            TokenKind::Use,
            TokenKind::Ident("std".to_string()),
            TokenKind::Dot,
            TokenKind::Ident("memory".to_string()),
            TokenKind::As,
            TokenKind::Ident("mem".to_string()),
            TokenKind::Use,
            TokenKind::Ident("a".to_string()),
            TokenKind::Dot,
            TokenKind::Ident("b".to_string()),
            TokenKind::Dot,
            TokenKind::Ident("NestedModule".to_string()),
            TokenKind::As,
            TokenKind::Ident("D".to_string()),
            TokenKind::Eof,
        ]
    );
}
