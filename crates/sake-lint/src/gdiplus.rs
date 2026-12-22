//! GDI+ (gdiplus) の関数は Windows 実機の出力をオラクルに持ち、数は `Real` でだけ計算する。
//!
//! gdiplus の規則 (式の順序、許容の幅、潰れた長方形の境、巨大な角の割り方) は文書に無く、Windows 実機の格子と全ての行で照らして
//! 決めた。どのゲストも呼ばない関数を表へ足すと、その関数は Windows と照らさないまま動く。`gdiplus-measured` は、win/gdiplus/ の表の
//! 全ての関数を、golden のある guest/gdip*.c が呼び、guest/gdiplus.def が書き出すことを確かめる (IMPORT の宣言は呼び出しに数えない)。
//!
//! Rust の `f32` の四則は NaN の内容を決めず、GDI+ は行列や点にそれを残す。`gdiplus-real` は、win/gdiplus/ の製品のコードで
//! `f32`・`f64` を使うのを real.rs (`Real` の中) だけにする。

use crate::{Repo, Report, Rule};

/// gdiplus の置き場。
const HOME: &str = "crates/sake/src/win/gdiplus/";
/// `Real` の置き場。
const REAL: &str = "crates/sake/src/win/gdiplus/real.rs";
/// `Real` の証明と試験の置き場。
const REAL_PARTS: &str = "crates/sake/src/win/gdiplus/real/";
/// gdiplus の書き出しの一覧。
const DEF: &str = "guest/gdiplus.def";

/// `text` に、英数字と `_` に挟まれていない語 `word` があるか。
fn has_word(text: &str, word: &str) -> bool {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        let before = text.get(..at).and_then(|head| head.chars().next_back());
        let after = text.get(at.saturating_add(word.len())..).and_then(|tail| tail.chars().next());
        !before.is_some_and(part) && !after.is_some_and(part)
    })
}

/// 表の全ての関数を golden のあるゲストが呼び、gdiplus.def が書き出す。
fn measured(repo: &Repo, report: &mut Report) {
    let guests: Vec<&str> = repo.under("guest/gdip", ".c").filter(|(path, _)| repo.has(&path.replace(".c", ".golden"))).map(|(_, text)| text).collect();
    let def = if repo.has(DEF) { repo.text(DEF) } else { "" };
    let mut found = false;
    for (path, text) in repo.under(HOME, ".rs") {
        for (at, name) in crate::apis::table_names(text, "Gdiplus") {
            found = true;
            if !guests.iter().any(|guest| guest.lines().any(|line| !line.starts_with("IMPORT ") && has_word(line, name))) {
                report.add(path, at, format!("`{name}` を golden のある guest/gdip*.c が呼ばない (Windows 実機のオラクルが無い)"));
            }
            if !def.lines().any(|line| line.trim().split('@').next() == Some(name)) {
                report.add(path, at, format!("`{name}` が {DEF} に無い (ゲストが import できない)"));
            }
        }
    }
    if !found {
        report.add(HOME, 1, "gdiplus の表に関数が無い");
    }
}

/// `f32`・`f64` は real.rs の中だけ。
fn only_real(repo: &Repo, report: &mut Report) {
    if !repo.has(REAL) {
        report.add(REAL, 1, "`Real` の置き場が無い");
    }
    for (path, at, line) in repo.code_lines(HOME, &[REAL]) {
        if !path.starts_with(REAL_PARTS) && (has_word(line, "f32") || has_word(line, "f64")) {
            report.add(path, at, "GDI+ の数を `f32`・`f64` で計算する (NaN の内容がホストで変わる。`Real` を使う)");
        }
    }
}

/// 自己試験: ゲストから関数の呼び出しを消す (宣言は残る)。
fn uncalled(repo: &mut Repo) {
    repo.edit("guest/gdipmat.c", |text| text.lines().filter(|line| line.starts_with("IMPORT ") || !line.contains("GdipInvertMatrix")).fold(String::new(), |all, line| all + line + "\n"));
}

/// 自己試験: ゲストの呼ばない関数を表へ足す (移植が進んでも測られない、GDI+ に無い名前)。
fn unmeasured(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/gdiplus/matrix.rs", |text| text.replace("    api!(Gdiplus, \"GdipCloneMatrix\"", "    api!(Gdiplus, \"GdipCloneNothing\", create_matrix),\n    api!(Gdiplus, \"GdipCloneMatrix\""));
}

/// 自己試験: 実機の出力を消す。
fn no_golden(repo: &mut Repo) {
    repo.remove("guest/gdipmat.golden");
}

/// 自己試験: 行列の計算を `f32` で書く。
fn raw_float(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/gdiplus/matrix/rules.rs", |text| text.replace("    a * b + c * d", "    Real::from_bits((f32::from_bits(a.bits()) * f32::from_bits(b.bits())).to_bits()) + c * d"));
}

/// GDI+ の関数のオラクルの規則。
pub(crate) const MEASURED: Rule = Rule {
    id: "gdiplus-measured",
    kind: crate::Kind::Ledger,
    about: "gdiplus の関数 (win/gdiplus/ の表) は全て golden のある guest/gdip*.c が呼び、gdiplus.def が書き出す",
    check: measured,
    breaks: &[uncalled, unmeasured, no_golden],
};

/// GDI+ の数の型の規則。
pub(crate) const REAL_ONLY: Rule = Rule {
    id: "gdiplus-real",
    kind: crate::Kind::Ledger,
    about: "win/gdiplus/ で f32・f64 を使うのは real.rs (NaN の内容まで SSE と同じ Real の四則) の中だけ",
    check: only_real,
    breaks: &[raw_float],
};
