//! lint の表: どの crate も同じ lint を拒否し、その場で黙らせない。

use crate::rules::ROOT_MANIFEST;
use crate::{Repo, Report, exceptions};

/// どのクレートでも拒否する lint。
const REQUIRED: [&str; 16] = [
    "unsafe_code = \"forbid\"",
    "missing_docs = \"deny\"",
    "unwrap_used = \"deny\"",
    "expect_used = \"deny\"",
    "panic = \"deny\"",
    "unreachable = \"deny\"",
    "todo = \"deny\"",
    "unimplemented = \"deny\"",
    "as_conversions = \"deny\"",
    "indexing_slicing = \"deny\"",
    "wildcard_enum_match_arm = \"deny\"",
    "match_wildcard_for_single_variants = \"deny\"",
    "all = { level = \"deny\", priority = -1 }",
    "pedantic = { level = \"deny\", priority = -1 }",
    "nursery = { level = \"deny\", priority = -1 }",
    "let_underscore_must_use = \"deny\"",
];

/// 実 CPU との突き合わせの表 (ここだけが `ORACLE_ALLOWS` を足せる)。
const X86_ORACLE_MANIFEST: &str = "checks/x86-oracle/Cargo.toml";
/// 自己テストが壊す、ワークスペースの外の表。
pub(crate) const TESTFLOAT_MANIFEST: &str = "checks/testfloat/Cargo.toml";

/// ワークスペースの外で clippy にかける Rust (CI の lint の job が同じ一覧を回す)。
const OUTSIDE_MANIFESTS: [&str; 5] = ["checks/arm64-oracle/Cargo.toml", X86_ORACLE_MANIFEST, TESTFLOAT_MANIFEST, "checks/sst/Cargo.toml", "fuzz/Cargo.toml"];

/// ワークスペースの外でも誤りにする clippy の組。
const OUTSIDE_REQUIRED: [&str; 3] = [
    "all = { level = \"deny\", priority = -1 }",
    "pedantic = { level = \"deny\", priority = -1 }",
    "nursery = { level = \"deny\", priority = -1 }",
];

/// 実 CPU との突き合わせだけが足してよい許し (乱数の語の下位のビットを取り、浮動小数を CPU と同じ向きに変換する)。
const ORACLE_ALLOWS: [&str; 3] = ["cast_possible_truncation", "cast_sign_loss", "cast_precision_loss"];

/// 表の中の `名前 = "allow"` の名前。
fn allowed(text: &str) -> Vec<&str> {
    text.lines().filter_map(|line| line.trim().strip_suffix(" = \"allow\"")).collect()
}

/// どの表も、ワークスペースの表が理由を書いて許した lint の他は許さない。
fn allows_within(path: &str, text: &str, root: &[&str], report: &mut Report) {
    for name in allowed(text) {
        let oracle = path == X86_ORACLE_MANIFEST && ORACLE_ALLOWS.contains(&name);
        if !root.contains(&name) && !oracle {
            report.add(path, 1, format!("`{name} = \"allow\"` はワークスペースの表に無い許し。コードを直すか、ワークスペースの表に理由と一緒に書く"));
        }
    }
}

pub fn required_lints(repo: &Repo, report: &mut Report) {
    let root = repo.text(ROOT_MANIFEST);
    let all: Vec<&str> = REQUIRED.iter().copied().chain(["arithmetic_side_effects = \"deny\""]).collect();
    for lint in &all {
        if !root.contains(lint) {
            report.add(ROOT_MANIFEST, 1, format!("ワークスペースの lint に `{lint}` が無い"));
        }
    }
    let root_allows = allowed(root);
    for path in OUTSIDE_MANIFESTS {
        let text = repo.text(path);
        for lint in OUTSIDE_REQUIRED {
            if !text.contains(lint) {
                report.add(path, 1, format!("ワークスペースの外の lint の表に `{lint}` が無い"));
            }
        }
        allows_within(path, text, &root_allows, report);
    }
    // 自分の表を持つ crate は、docs/exceptions.toml の例外が外した lint の他は全てを持つ。
    let ledger = exceptions::exceptions(repo, report);
    for (path, text) in repo.under("crates/", "/Cargo.toml") {
        let normalized = text.replace("\r\n", "\n");
        let text = normalized.as_str();
        let exception = exceptions::find(&ledger, "required-lints", path);
        if text.contains("[lints]\nworkspace = true") {
            if exception.is_some() {
                report.add(path, 1, "ワークスペースの表を使っているのに docs/exceptions.toml に例外がある (消す)");
            }
            continue;
        }
        let Some(exception) = exception else {
            report.add(path, 1, "`[lints] workspace = true` が無く、docs/exceptions.toml にも例外が無い");
            continue;
        };
        allows_within(path, text, &root_allows, report);
        for lint in &all {
            let name = lint.split(' ').next().unwrap_or("");
            let omitted = exception.omits.iter().any(|omit| omit == name);
            match (text.contains(lint), omitted) {
                (false, false) => report.add(path, 1, format!("lint の表に `{lint}` が無い (例外が外したのは {:?} だけ)", exception.omits)),
                (true, true) => report.add(path, 1, format!("`{name}` は表にあるのに例外が外している (例外から消す)")),
                (true, false) | (false, true) => {}
            }
        }
    }
}


pub(crate) fn rust_files(repo: &Repo) -> impl Iterator<Item = (&str, &str)> {
    repo.under("crates/", ".rs").chain(repo.under("checks/", ".rs")).chain(repo.under("fuzz/", ".rs"))
}

/// lint をその場で黙らせる属性が無い。字句へ分けるのは規則の自己試験で一番重い仕事なので、中身の同じファイルは分け直さない ([`Report::of_file`])。
pub fn no_local_allow(repo: &Repo, report: &mut Report) {
    for (path, text) in rust_files(repo) {
        report.of_file(path, text, false, |path, text, _, report| {
            let mut lines = Vec::new();
            if let Some(stream) = crate::syntax::tokens(path, text, report) {
                crate::syntax::silencing_attributes(stream, &mut lines);
            }
            for line in lines {
                report.add(path, line, "lint をその場で黙らせない (cfg_attr の中も)。コードを直す");
            }
        });
    }
}

/// 実 CPU で命令を走らせる oracle。
pub(crate) const ORACLE_RS: &str = "checks/x86-oracle/src/lib.rs";

/// 機械語を関数として呼ぶ関数 (本体に `transmute(` があるもの) は `unsafe fn` で、`# Safety` に
/// 呼び出し側の約束を書く。安全な関数のまま任意のバイト列を走らせない。
pub fn unsafe_entry(repo: &Repo, report: &mut Report) {
    let text = repo.text(ORACLE_RS);
    let lines: Vec<&str> = text.lines().collect();
    let mut header: Option<(usize, &str)> = None;
    for (at, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("pub fn ") || trimmed.starts_with("fn ") || trimmed.starts_with("pub unsafe fn ") || trimmed.starts_with("unsafe fn ") {
            header = Some((at, trimmed));
        }
        if line.contains("transmute(")
            && let Some((start, head)) = header
        {
            let documented = lines.get(..start).unwrap_or(&[]).iter().rev().take_while(|line| line.trim_start().starts_with("///")).any(|line| line.contains("# Safety"));
            if !head.contains("unsafe fn ") || !documented {
                report.add(ORACLE_RS, start.saturating_add(1), "機械語を呼ぶ関数が unsafe fn でないか、# Safety に呼び出し側の約束が無い");
            }
        }
    }
    if !text.contains("transmute(") {
        report.add(ORACLE_RS, 1, "oracle が機械語を呼ぶ所 (transmute) が無い");
    }
}

/// 自己試験: 条件付きの属性の中の allow。
pub(crate) fn conditional_allow(repo: &mut Repo) {
    repo.append(crate::apis::API_RS, "#[cfg_attr(test, derive(Debug), allow(dead_code))]\nstruct Unused;\n");
}

/// 自己試験: マクロの中の、条件付きの属性の中の expect。
pub(crate) fn allow_in_macro(repo: &mut Repo) {
    repo.append("crates/sake-cpu/src/lib.rs", "macro_rules! quiet { () => { #[cfg_attr(all(test, unix), expect(dead_code))] fn quiet() {} }; }\n");
}
