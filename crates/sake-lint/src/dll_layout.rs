//! 関数の表の行は、その DLL のディレクトリに置く (構造レビュー 86fb192 P0-1・P1-5)。
//!
//! `api!("kernel32", …)` の行は `crates/sake/src/win/kernel32/` の下 (か `win/kernel32.rs`) にだけ書ける。
//! 置き場所を「追加した時期」で決めると、共有のモジュールに別の DLL の関数が混ざり、状態と依存の境界が
//! 見えなくなる。sake 自身の C のランタイム (`api!("sake", …)`) は `win/crt` に置く。

use crate::{Repo, Report, Rule};

/// 表の行を探す場所。
const WIN: &str = "crates/sake/src/win/";

/// DLL の名前から、置くディレクトリへ (同じ名前でないものだけ)。
const DIRECTORIES: [(&str, &str); 1] = [("sake", "crt")];

/// `module` の行を置くディレクトリ。
fn directory(module: &str) -> &str {
    DIRECTORIES.iter().find(|(name, _)| *name == module).map_or(module, |(_, directory)| directory)
}

/// 表の行の DLL の名前 (`api!("<名前>"` の形の行だけ。マクロの定義の `$module` は見ない)。
fn modules(code: &str) -> impl Iterator<Item = &str> {
    code.match_indices("api!(\"").filter_map(|(at, found)| {
        let rest = code.get(at.saturating_add(found.len())..)?;
        rest.split_once('"').map(|(module, _)| module)
    })
}

/// 表の行は、その DLL のディレクトリの下にある。
fn dll_layout(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(WIN, ".rs") {
        let inside = path.trim_start_matches(WIN);
        for (at, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            for module in modules(code) {
                let directory = directory(module);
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
    about: "関数の表の行 api!(\"<DLL>\", …) は win/<DLL>/ の下に置く (共有のモジュールに別の DLL の関数を混ぜない)",
    check: dll_layout,
    breaks: &[
        |repo| repo.edit("crates/sake/src/win/kernel32/clock.rs", |text| text.replacen("    api!(\"kernel32\", \"GetTickCount\", get_tick_count),\n", "    api!(\"kernel32\", \"GetTickCount\", get_tick_count),\n    api!(\"winmm\", \"timeGetTime\", get_tick_count),\n", 1)),
        |repo| repo.append("crates/sake/src/win/kernel32/codepage/mod.rs", "\n// 戻す\npub static CHARS: [Api; 1] = [api!(\"user32\", \"CharNextA\", get_acp)];\n"),
    ],
};
