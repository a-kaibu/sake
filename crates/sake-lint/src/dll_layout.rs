//! 関数の表の行は、その DLL のディレクトリに置く (構造レビュー 86fb192 P0-1・P1-5)。
//!
//! `api!(Kernel32, …)` の行は `crates/sake/src/win/kernel32/` の下 (か `win/kernel32.rs`) にだけ書ける。
//! 置き場所を「追加した時期」で決めると、共有のモジュールに別の DLL の関数が混ざり、状態と依存の境界が
//! 見えなくなる。sake 自身の C のランタイム (`api!(Sake, …)`) は `win/crt` に置く。
//!
//! 関数は DLL ごとの表 (`win/<DLL>/mod.rs` の `TABLES`、`Dll::tables` が引く) からだけ探すので、
//! `win/<DLL>/` の下の `static APIS` は全てその `TABLES` に並べる。並べ忘れた表の関数は import で見つからない。

use crate::{Repo, Report, Rule};

/// 表の行を探す場所。
const WIN: &str = "crates/sake/src/win/";

/// DLL の名前から、置くディレクトリへ (同じ名前でないものだけ)。
const DIRECTORIES: [(&str, &str); 1] = [("sake", "crt")];

/// `module` の行を置くディレクトリ。
fn directory(module: &str) -> &str {
    DIRECTORIES.iter().find(|(name, _)| *name == module).map_or(module, |(_, directory)| directory)
}


/// `win/<DLL>/` の下のファイル `inside` (`<DLL>/` からの道) の `APIS` を、`<DLL>/mod.rs` から指す道。
fn table_path(inside: &str) -> String {
    let module = inside.trim_end_matches(".rs").trim_end_matches("mod").trim_end_matches('/');
    if module.is_empty() { "APIS".to_owned() } else { format!("{}::APIS", module.replace('/', "::")) }
}

/// `text` の `static TABLES: [..] = [ … ];` に並ぶ道 (`&` を除く)。無ければ `None`。
fn listed_tables(text: &str) -> Option<Vec<String>> {
    let start = text.find("static TABLES: [&[crate::win::api::Api];")?;
    let body = text.get(start..)?.split_once("] = [")?.1.split_once("];")?.0;
    Some(body.split(',').map(|item| item.trim().trim_start_matches('&').to_owned()).filter(|item| !item.is_empty()).collect())
}

/// 各 DLL の `static APIS` が、その DLL の `TABLES` にちょうど一度ずつ並ぶ。
fn tables_listed(repo: &Repo, report: &mut Report) {
    let mut found: std::collections::BTreeMap<&str, Vec<String>> = std::collections::BTreeMap::new();
    for (path, text) in repo.under(WIN, ".rs") {
        let Some((dll, inside)) = path.trim_start_matches(WIN).split_once('/') else { continue };
        if text.lines().any(|line| line.trim_start().starts_with("pub static APIS: [Api;")) {
            found.entry(dll).or_default().push(table_path(inside));
        }
    }
    for (dll, mut expected) in found {
        let mod_rs = format!("{WIN}{dll}/mod.rs");
        let Some(mut listed) = listed_tables(repo.text(&mod_rs)) else {
            report.add(&mod_rs, 1, format!("win/{dll}/ に関数の表があるのに TABLES が無い"));
            continue;
        };
        expected.sort();
        let before = listed.len();
        listed.sort();
        listed.dedup();
        if listed.len() != before {
            report.add(&mod_rs, 1, "TABLES に同じ表が二度ある");
        }
        for missing in expected.iter().filter(|table| !listed.contains(table)) {
            report.add(&mod_rs, 1, format!("{missing} が TABLES に無い (その表の関数は見つからない)"));
        }
        for extra in listed.iter().filter(|table| !expected.contains(table)) {
            report.add(&mod_rs, 1, format!("TABLES の {extra} は win/{dll}/ の表ではない"));
        }
    }
}

/// 表の行は、その DLL のディレクトリの下にあり、その DLL の表に並ぶ。
fn dll_layout(repo: &Repo, report: &mut Report) {
    tables_listed(repo, report);
    for (path, text) in repo.under(WIN, ".rs") {
        let inside = path.trim_start_matches(WIN);
        for (at, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            for (module, _) in crate::apis::api_rows(code) {
                let directory = directory(&module);
                if !inside.starts_with(&format!("{directory}/")) && inside != format!("{directory}.rs") {
                    report.add(path, at.saturating_add(1), format!("{module} の関数の表の行が win/{directory}/ の外にある"));
                }
            }
        }
    }
}

/// 規則 dll-layout と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "dll-layout",
    kind: crate::Kind::Structure,
    about: "関数の表の行 api!(<DLL>, …) は win/<DLL>/ の下に置き (共有のモジュールに別の DLL の関数を混ぜない)、その表は win/<DLL>/mod.rs の TABLES に並べる",
    check: dll_layout,
    breaks: &[
        |repo| repo.edit("crates/sake/src/win/kernel32/clock.rs", |text| text.replacen("    api!(Kernel32, \"GetTickCount\", get_tick_count),\n", "    api!(Kernel32, \"GetTickCount\", get_tick_count),\n    api!(Winmm, \"timeGetTime\", get_tick_count),\n", 1)),
        |repo| repo.append("crates/sake/src/win/kernel32/codepage/mod.rs", "\n// 戻す\npub static CHARS: [Api; 1] = [api!(User32, \"CharNextA\", get_acp)];\n"),
        |repo| repo.edit("crates/sake/src/win/user32/mod.rs", |text| text.replacen("    &menu::system::APIS,\n", "", 1)),
        |repo| repo.edit("crates/sake/src/win/user32/mod.rs", |text| text.replacen("    &menu::system::APIS,\n", "    &menu::system::APIS,\n    &menu::system::APIS,\n", 1)),
        |repo| repo.edit("crates/sake/src/win/gdi32/mod.rs", |text| text.replacen("    &text::APIS,\n", "    &text::APIS,\n    &super::user32::rects::APIS,\n", 1)),
    ],
};
