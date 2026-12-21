//! コマンド行の分け方 (`blank`・`ends_program`・`argument`) の性質。引用と `\` の畳み方の Windows 実機との照合は
//! guest/cmdargv.c の縦断試験 (長さ 5 までの全ての並び)。

use super::{argument, blank, ends_program};

/// 引数の間の空きは必ずプログラムの名前も終え、`"` と `\` はどちらでもない。
#[kani::proof]
#[kani::unwind(1)]
fn argv_separators() {
    let unit: u16 = kani::any();
    if blank(unit) {
        assert!(ends_program(unit));
    }
    if ends_program(unit) {
        assert!(unit <= 0x20);
    }
}

/// 引数は元の単位より長くならず、残りは空か空きで始まる (進むので分け方は必ず終わる)。
#[kani::proof]
#[kani::unwind(6)]
fn argv_split_never_grows() {
    let line: [u16; 3] = kani::any();
    let (out, rest) = argument(&line);
    assert!(out.len() + rest.len() <= line.len());
    assert!(rest.is_empty() || blank(rest[0]));
    if !blank(line[0]) {
        assert!(rest.len() < line.len());
    }
}
