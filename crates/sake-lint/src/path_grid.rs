//! shlwapi の純な文字列の関数は、Windows 実機の格子 (guest/pathgrid.h・guest/strgrid.h) をオラクルに持つ ([`GRIDS`])。
//!
//! パスの関数の規則は格子の出力 (英語版の guest/pathgrid.golden・pathgridw.golden と日本語版の pathgrid.ja-golden) と
//! 全ての行で照らして決めた。格子に無い関数を crates/sake/src/win/shlwapi/path.rs の表へ足すと、その関数は Windows と
//! 照らさないまま動く。部分文字列を探す関数 (win/shlwapi/find.rs の表の `StrStr...`) も、guest/strgrid.h の格子と
//! 全ての行で照らして決めた。ここは、表の `Path...A`・`Path...W` の全てを格子が `PG(Path...)` で呼び、guest/shlwapi.def が
//! 書き出し、三つの golden が揃っていることを確かめる (呼び出しは格子のバッファ `buf` を渡す形で探す。宣言の `PG(...)(PTCH` は数えない)。
//! 格子の字の書き方 (put_unit) は ASCII の `L` を `%` で書く: そのまま書くと先頭の字の印 `L` と紛れ、試験が別の文字列と
//! 照らす (`\\?\VOLUME{..}` の行で起きた)。

use crate::{Repo, Report, Rule};

/// パスの関数の表。
const TABLE: &str = "crates/sake/src/win/shlwapi/path.rs";
/// パスの格子のゲスト。
const GRID: &str = "guest/pathgrid.h";
/// 部分文字列を探す関数の表。
const FIND_TABLE: &str = "crates/sake/src/win/shlwapi/find.rs";
/// 部分文字列の格子のゲスト。
const FIND_GRID: &str = "guest/strgrid.h";
/// shlwapi の書き出しの一覧。
const DEF: &str = "guest/shlwapi.def";

/// 表と、その全ての関数を呼ぶ格子の組。
struct Grid {
    /// API の表のあるファイル。
    table: &'static str,
    /// 格子のゲスト。
    grid: &'static str,
    /// 名前から A・W を除いた関数の呼び出しの、名前の前と後ろ。
    call: (&'static str, &'static str),
    /// golden (英語版の A と W、日本語版の A)。
    goldens: [&'static str; 3],
}

/// 全ての格子。
const GRIDS: [Grid; 2] = [
    Grid { table: TABLE, grid: GRID, call: ("PG(", ")(buf"), goldens: ["guest/pathgrid.golden", "guest/pathgridw.golden", "guest/pathgrid.ja-golden"] },
    Grid { table: FIND_TABLE, grid: FIND_GRID, call: ("add_place(SG(", ")(text"), goldens: ["guest/strgrid.golden", "guest/strgridw.golden", "guest/strgrid.ja-golden", "guest/strgridw.ja-golden"] },
];

/// put_unit が ASCII の `L` をそのまま書かない印。
const ASCII_L: &str = "unit != '%' && unit != 'L')";

/// 表の関数の名前 (`api!(Shlwapi, "名前"` の名前) と行。
fn table_names(text: &str) -> Vec<(usize, &str)> {
    let mut names = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if let Some(rest) = line.trim_start().strip_prefix("api!(Shlwapi, \"")
            && let Some((name, _)) = rest.split_once('"')
        {
            names.push((at.saturating_add(1), name));
        }
    }
    names
}

/// `grid` の表の全ての関数を格子が呼び、shlwapi.def が書き出し、golden が揃う。
fn covered(repo: &Repo, report: &mut Report, grid: &Grid) {
    if !repo.has(grid.table) {
        report.add(grid.table, 1, "関数の表が無い");
        return;
    }
    let names = table_names(repo.text(grid.table));
    if names.is_empty() {
        report.add(grid.table, 1, "関数の表に関数が無い");
    }
    let source = if repo.has(grid.grid) { repo.text(grid.grid) } else { "" };
    let def = if repo.has(DEF) { repo.text(DEF) } else { "" };
    let (before, after) = grid.call;
    for (at, name) in names {
        let Some(base) = name.strip_suffix('A').or_else(|| name.strip_suffix('W')) else {
            report.add(grid.table, at, format!("`{name}` は A か W で終わらない"));
            continue;
        };
        if !source.contains(&format!("{before}{base}{after}")) {
            report.add(grid.table, at, format!("`{name}` を {} の格子が呼ばない (Windows 実機のオラクルが無い)", grid.grid));
        }
        if !def.lines().any(|line| line.trim().split('@').next() == Some(name)) {
            report.add(grid.table, at, format!("`{name}` が {DEF} に無い (格子のゲストが import できない)"));
        }
    }
    for golden in grid.goldens {
        if !repo.has(golden) {
            report.add(grid.grid, 1, format!("{golden} が無い (格子を Windows 実機で測った出力)"));
        }
    }
}

/// 全ての格子 ([`GRIDS`]) が表を覆い、パスの格子の字の書き方が先頭の字の印と紛れない。
fn path_grid(repo: &Repo, report: &mut Report) {
    for grid in &GRIDS {
        covered(repo, report, grid);
    }
    if !repo.has(GRID) || !repo.text(GRID).contains(ASCII_L) {
        report.add(GRID, 1, format!("put_unit が ASCII の `L` をそのまま書く (`{ASCII_L}` が無い。先頭の字の印 `L` と紛れる)"));
    }
}

/// 自己試験: 格子から関数の呼び出しを消す。
fn uncalled(repo: &mut Repo) {
    repo.edit(GRID, |text| text.replace("PG(PathRemoveBlanks)(buf);", "buf[0] = buf[0];"));
}

/// 自己試験: 格子に無い関数を表へ足す。
fn unmeasured(repo: &mut Repo) {
    repo.edit(TABLE, |text| text.replace("    api!(Shlwapi, \"PathRemoveFileSpecA\"", "    api!(Shlwapi, \"PathCompactPathA\", path_remove_file_spec_a),\n    api!(Shlwapi, \"PathRemoveFileSpecA\""));
}

/// 自己試験: put_unit が ASCII の `L` をそのまま書く。
fn ambiguous_l(repo: &mut Repo) {
    repo.edit(GRID, |text| text.replace(" && unit != 'L')", ")"));
}

/// 自己試験: 日本語版の golden を消す。
fn no_japanese(repo: &mut Repo) {
    repo.remove("guest/pathgrid.ja-golden");
}

/// 自己試験: 部分文字列の格子から StrRStrI の呼び出しを消す。
fn unsearched(repo: &mut Repo) {
    repo.edit(FIND_GRID, |text| text.replace("add_place(SG(StrRStrI)(text", "add_place(SG(StrStrI)(text"));
}

/// 自己試験: 格子に無い関数を部分文字列の表へ足す。
fn unmeasured_search(repo: &mut Repo) {
    repo.edit(FIND_TABLE, |text| text.replace("    api!(Shlwapi, \"StrStrA\"", "    api!(Shlwapi, \"StrStrNW\", str_str_w),\n    api!(Shlwapi, \"StrStrA\""));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "path-grid",
    kind: crate::Kind::Ledger,
    about: "shlwapi のパスの関数 (win/shlwapi/path.rs の表) と部分文字列を探す関数 (win/shlwapi/find.rs の表) は全て Windows 実機の格子 guest/pathgrid.h・guest/strgrid.h が呼び、shlwapi.def が書き出し、英語版と日本語版の golden が揃う",
    check: path_grid,
    breaks: &[uncalled, unmeasured, ambiguous_l, no_japanese, unsearched, unmeasured_search],
};
