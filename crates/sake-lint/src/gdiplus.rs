//! GDI+ (gdiplus) と Direct2D (d2d1) の関数は Windows 実機の出力をオラクルに持ち、数は `Real` でだけ計算する。
//!
//! 二つの DLL の規則 (式の順序、許容の幅、潰れた長方形の境、巨大な角の割り方) は文書に無く、Windows 実機の格子と全ての行で照らして
//! 決めた。どのゲストも呼ばない関数を表へ足すと、その関数は Windows と照らさないまま動く。`dll-measured` は、[`MEASURED_DLLS`] の表の
//! 全ての関数を、golden のあるその DLL のゲストが呼び、guest/<DLL>.def が書き出すことを確かめる (IMPORT の宣言は呼び出しに数えない)。
//!
//! Rust の `f32` の四則は NaN の内容を決めず、GDI+ と Direct2D は行列や点にそれを残す。`real-only` は、win/gdiplus/ と win/d2d1/ の製品のコードで
//! `f32`・`f64` を使うのを real.rs (`Real` の中) だけにする。

use crate::{Repo, Report, Rule};

/// 表の全ての関数を実機と照らす DLL。
struct Measured {
    /// 表と規則の置き場。
    home: &'static str,
    /// `api!` の一つ目の語。
    table: &'static str,
    /// その DLL を測るゲストの名前の頭。
    guests: &'static str,
    /// 書き出しの一覧。
    def: &'static str,
}

/// GDI+。
const GDIPLUS: Measured = Measured { home: "crates/sake/src/win/gdiplus/", table: "Gdiplus", guests: "guest/gdip", def: "guest/gdiplus.def" };
/// Direct2D。
const DIRECT2D: Measured = Measured { home: "crates/sake/src/win/d2d1/", table: "D2d1", guests: "guest/d2d", def: "guest/d2d1.def" };
/// 規則が見る DLL の全て。
const MEASURED_DLLS: [&Measured; 2] = [&GDIPLUS, &DIRECT2D];
/// 数を `Real` でだけ計算する DLL の置き場。
const REAL_HOMES: [&str; 3] = [GDIPLUS.home, DIRECT2D.home, "crates/sake-vector/src/"];
/// `Real` の置き場。
const REAL: &str = "crates/sake-vector/src/real.rs";
/// `Real` の置き場の、ホストの数と行き来するファイル。
const REAL_FILES: [&str; 4] = [REAL, "crates/sake-vector/src/real/double.rs", "crates/sake-vector/src/real/proofs.rs", "crates/sake-vector/src/real/tests.rs"];

/// `text` に、英数字と `_` に挟まれていない語 `word` があるか。
fn has_word(text: &str, word: &str) -> bool {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        let before = text.get(..at).and_then(|head| head.chars().next_back());
        let after = text.get(at.saturating_add(word.len())..).and_then(|tail| tail.chars().next());
        !before.is_some_and(part) && !after.is_some_and(part)
    })
}

/// 表の全ての関数を golden のあるゲストが呼び、書き出しの一覧が書き出す。
fn measured(repo: &Repo, report: &mut Report) {
    for Measured { home, table, guests: head, def } in MEASURED_DLLS {
        let guests: Vec<&str> = repo.under(head, ".c").filter(|(path, _)| repo.has(&path.replace(".c", ".golden"))).map(|(_, text)| text).collect();
        let exports = if repo.has(def) { repo.text(def) } else { "" };
        let mut found = false;
        for (path, text) in repo.under(home, ".rs") {
            for (at, name) in crate::apis::table_names(text, table) {
                found = true;
                if !guests.iter().any(|guest| guest.lines().any(|line| !line.starts_with("IMPORT ") && has_word(line, name))) {
                    report.add(path, at, format!("`{name}` を golden のある {head}*.c が呼ばない (Windows 実機のオラクルが無い)"));
                }
                if !exports.lines().any(|line| line.trim().split('@').next() == Some(name)) {
                    report.add(path, at, format!("`{name}` が {def} に無い (ゲストが import できない)"));
                }
            }
        }
        if !found {
            report.add(home, 1, "表に関数が無い");
        }
    }
}

/// `f32`・`f64` は real.rs の中だけ。
fn only_real(repo: &Repo, report: &mut Report) {
    if !repo.has(REAL) {
        report.add(REAL, 1, "`Real` の置き場が無い");
    }
    for home in REAL_HOMES {
        for (path, at, line) in repo.code_lines(home, &REAL_FILES) {
            if has_word(line, "f32") || has_word(line, "f64") {
                report.add(path, at, "GDI+・Direct2D の数を `f32`・`f64` で計算する (NaN の内容がホストで変わる。sake-vector の `Real` を使う)");
            }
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

/// 自己試験: 測っていない Direct2D の関数を表へ足す。
fn unmeasured_direct2d(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/d2d1/api.rs", |text| text.replace("    api!(D2d1, \"D2D1Tan\"", "    api!(D2d1, \"D2D1ComputeMaximumScaleFactor\", tan),\n    api!(D2d1, \"D2D1Tan\""));
}

/// 自己試験: Direct2D の書き出しの一覧から消す。
fn unlisted(repo: &mut Repo) {
    repo.edit(DIRECT2D.def, |text| text.replace("D2D1SinCos@12", ""));
}

/// 自己試験: 行列の計算を `f32` で書く。
fn raw_float(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/gdiplus/matrix/rules.rs", |text| text.replace("    a * b + c * d", "    Real::from_bits((f32::from_bits(a.bits()) * f32::from_bits(b.bits())).to_bits()) + c * d"));
}

/// 自己試験: Direct2D の長さを `f32` で書く。
fn raw_direct2d_float(repo: &mut Repo) {
    repo.edit("crates/sake-vector/src/matrix.rs", |text| text.replace("(x * x + y * y + z * z).root()", "Real::of(f32::from_bits(x.bits()).hypot(f32::from_bits(y.bits()))) + z"));
}

/// GDI+ と Direct2D の関数のオラクルの規則。
pub(crate) const MEASURED: Rule = Rule {
    id: "dll-measured",
    kind: crate::Kind::Ledger,
    about: "gdiplus と d2d1 の表の関数は全て、golden のあるその DLL のゲスト (guest/gdip*.c・guest/d2d*.c) が呼び、guest/<DLL>.def が書き出す",
    check: measured,
    breaks: &[uncalled, unmeasured, no_golden, unmeasured_direct2d, unlisted],
};

/// GDI+ の数の型の規則。
pub(crate) const REAL_ONLY: Rule = Rule {
    id: "real-only",
    kind: crate::Kind::Ledger,
    about: "win/gdiplus/、win/d2d1/、sake-vector は f32・f64 を使わず、NaN の内容まで SSE と同じ sake-vector の Real で計算する",
    check: only_real,
    breaks: &[raw_float, raw_direct2d_float],
};
