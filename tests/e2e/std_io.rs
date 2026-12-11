use std::path::Path;

use crate::harness::{
    STR_SOURCE, compile_sources_and_output, compile_sources_and_run, compile_sources_with_stdin,
};

const ARR_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/arr.brf");
const IO_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/io.brf");
const LIBC_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/sys/libc.brf");
const TIC_TAC_TOE_SOURCE: &str = include_str!("../../docs/examples/tic_tac_toe.brf");

#[test]
fn prints_and_flushes_strings_to_stdout() {
    let output = compile_sources_and_output(
        "std_io_print",
        r#"
use std.IO
use std.Str

fn main(): int {
    IO.print("")
    IO.print("hello")
    IO.print(" ")
    IO.println("world")
    let utf8: Str = "café 🚀"
    IO.println(utf8)
    IO.print("a\0b")
    IO.flush()
    0
}
"#,
        &[
            Path::new(STR_SOURCE),
            Path::new(LIBC_SOURCE),
            Path::new(IO_SOURCE),
        ],
    );

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, "hello world\ncafé 🚀\na\0b".as_bytes());
}

#[test]
fn tic_tac_toe_example_interactive_games_and_exhaustive_ai_proof() {
    let std_sources = &[
        Path::new(ARR_SOURCE),
        Path::new(STR_SOURCE),
        Path::new(LIBC_SOURCE),
        Path::new(IO_SOURCE),
    ];

    // 1. Human goes first (X), blunders -> AI wins; also exercises invalid input recovery.
    let ai_win_as_o = compile_sources_with_stdin(
        "ttt_ai_win_as_o",
        TIC_TAC_TOE_SOURCE,
        std_sources,
        b"z\nx\n1\n1\n12\n\n2\n4\n",
    );
    assert_eq!(ai_win_as_o.status.code(), Some(0));
    let stdout = String::from_utf8(ai_win_as_o.stdout).expect("valid utf8");
    assert!(stdout.contains("Please enter X or O."), "{stdout}");
    assert!(stdout.contains("That square is already taken."), "{stdout}");
    assert!(
        stdout.contains("Please enter a number from 1 to 9."),
        "{stdout}"
    );
    assert!(stdout.contains("AI wins!"), "{stdout}");

    // 2. Human goes first (X) and plays optimally -> Tie.
    let tie_as_o = compile_sources_with_stdin(
        "ttt_tie_as_o",
        TIC_TAC_TOE_SOURCE,
        std_sources,
        b"x\n1\n9\n8\n3\n4\n",
    );
    assert_eq!(tie_as_o.status.code(), Some(0));
    let stdout = String::from_utf8(tie_as_o.stdout).expect("valid utf8");
    assert!(stdout.contains("It's a tie!"), "{stdout}");

    // 3. AI goes first (X), human blunders -> AI wins.
    let ai_win_as_x = compile_sources_with_stdin(
        "ttt_ai_win_as_x",
        TIC_TAC_TOE_SOURCE,
        std_sources,
        b"o\n2\n3\n9\n",
    );
    assert_eq!(ai_win_as_x.status.code(), Some(0));
    let stdout = String::from_utf8(ai_win_as_x.stdout).expect("valid utf8");
    assert!(stdout.contains("AI wins!"), "{stdout}");

    // 4. Exhaustively prove against ALL possible human move sequences (both X-first and O-first)
    //    that `best_move` never allows the human to win and achieves both wins and ties.
    let (prefix, _) = TIC_TAC_TOE_SOURCE
        .split_once("\nfn main(): int {")
        .expect("tic_tac_toe.brf should contain main");
    let exhaustive_source = format!(
        r#"{prefix}

fn verify_all(
    ref board: Arr(int),
    ai_turn: bln,
    ai_mark: int,
    human_mark: int,
    ref ai_wins: int,
    ref ties: int
): int {{
    let w: int = winner(board)
    if w == human_mark {{ ret 1 }}
    if w == ai_mark {{
        ai_wins += 1
        ret 0
    }}
    if is_full(board) {{
        ties += 1
        ret 0
    }}

    if ai_turn {{
        let mv: ulng = best_move(board, ai_mark, human_mark)
        if mv >= 9 || board.(mv) != 0 {{ ret 2 }}
        board.(mv) = ai_mark
        let err: int = verify_all(board, false, ai_mark, human_mark, ai_wins, ties)
        board.(mv) = 0
        err
    }} else {{
        for i: ulng in 0..9 {{
            if board.(i) == 0 {{
                board.(i) = human_mark
                let err: int = verify_all(board, true, ai_mark, human_mark, ai_wins, ties)
                board.(i) = 0
                if err != 0 {{ ret err }}
            }}
        }}
        0
    }}
}}

fn main(): int {{
    let board: Arr(int) = [0, 0, 0, 0, 0, 0, 0, 0, 0]
    let ai_wins_second: int = 0
    let ties_second: int = 0
    let e1: int = verify_all(board, false, 2, 1, ai_wins_second, ties_second)
    if e1 != 0 || ai_wins_second == 0 || ties_second == 0 {{ ret 10 + e1 }}

    let ai_wins_first: int = 0
    let ties_first: int = 0
    let e2: int = verify_all(board, true, 1, 2, ai_wins_first, ties_first)
    if e2 != 0 || ai_wins_first == 0 || ties_first == 0 {{ ret 20 + e2 }}

    0
}}
"#
    );
    assert_eq!(
        compile_sources_and_run("ttt_exhaustive_ai", &exhaustive_source, std_sources),
        0
    );
}
