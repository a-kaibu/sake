//! 台帳 (docs/*.toml・architecture.toml・compat/ の設定) は crate::doc が型として読む。行ごとの
//! 文字列の処理で読むと、欄の欠け・未知の欄・複数行の値の読み違いを見落とす。
//!
//! - 台帳のパス (定数でも文字列でも) を `text(`・`under(` に渡すのは crate::doc だけ。
//! - TOML を読む (`toml::`) のも crate::doc だけ。

use crate::{Repo, Report, Rule};

/// sake-lint のコード。
const LINT_SRC: &str = "crates/sake-lint/src/";
/// 台帳を読む所。
const DOC_RS: &str = "crates/sake-lint/src/doc.rs";
/// この規則のファイル (規則の説明に台帳の読み方の名前が出る)。
const TYPED_RS: &str = "crates/sake-lint/src/typed.rs";

/// `path` が台帳か (docs/ の TOML、構成表、互換設定の置き場)。
fn is_ledger(path: &str) -> bool {
    (path.starts_with("docs/") && std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))) || path == "architecture.toml" || path == "compat/"
}

/// 行の `const NAME: &str = "値";` の NAME と値。
fn constant(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start().trim_start_matches("pub(crate) ").trim_start_matches("pub ").strip_prefix("const ")?;
    let (name, rest) = rest.split_once(": &str = \"")?;
    Some((name, rest.strip_suffix("\";")?))
}

/// 台帳を crate::doc を通さずに読まない。
pub(crate) fn typed_ledgers(repo: &Repo, report: &mut Report) {
    let sources: Vec<(&str, &str)> = repo.under(LINT_SRC, ".rs").collect();
    let names: Vec<&str> =
        sources.iter().flat_map(|(_, text)| text.lines()).filter_map(constant).filter(|(_, value)| is_ledger(value)).map(|(name, _)| name).collect();
    if names.is_empty() {
        report.add(LINT_SRC, 1, "台帳のパスの定数が一つも見つからない");
    }
    for (path, text) in sources.into_iter().filter(|(path, _)| *path != DOC_RS && *path != TYPED_RS) {
        for (at, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            let line_no = at.saturating_add(1);
            let literals: Vec<&str> = code.split('"').skip(1).step_by(2).collect();
            let named = names.iter().copied().chain(literals.iter().copied().filter(|literal| is_ledger(literal)).map(|_| ""));
            for name in named {
                let quoted = |call: &str| if name.is_empty() { format!("{call}(\"") } else { format!("{call}({name}") };
                if code.contains(&quoted("text")) || code.contains(&quoted("under")) {
                    let shown = if name.is_empty() { "台帳のパス" } else { name };
                    report.add(path, line_no, format!("{shown} を文字として読んでいる: 台帳は crate::doc::load・load_under で型として読む"));
                }
            }
            if code.contains("toml::") {
                report.add(path, line_no, "TOML を読むのは crate::doc だけ (欄の欠けと未知の欄の扱いを揃える)");
            }
        }
    }
}

/// 自己試験: 台帳を行ごとに読む。
pub(crate) fn raw_lines(repo: &mut Repo) {
    repo.append("crates/sake-lint/src/verified.rs", "fn count(repo: &Repo) -> usize { repo.text(APIS_TOML).lines().count() }");
}

/// 自己試験: 台帳のパスを文字列で書いて読む。
pub(crate) fn raw_literal(repo: &mut Repo) {
    repo.append("crates/sake-lint/src/ledger.rs", &["fn ids(repo: &Repo) -> usize { repo.text(\"docs/", "invariants.toml\").matches(\"id =\").count() }"].concat());
}

/// 自己試験: crate::doc の外で TOML を読む。
pub(crate) fn own_parser(repo: &mut Repo) {
    repo.append("crates/sake-lint/src/arch.rs", &["fn table(text: &str) -> bool { text.parse::<to", "ml::Table>().is_ok() }"].concat());
}

/// 自己試験: 互換設定の置き場を文字として読む。
pub(crate) fn raw_dir(repo: &mut Repo) {
    repo.append("crates/sake-lint/src/compat.rs", "fn count(repo: &Repo) -> usize { repo.under(COMPAT_DIR, \".toml\").count() }");
}

/// 規則 typed-ledgers と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "typed-ledgers",
    kind: crate::Kind::Structure,
    about: "台帳 (docs/*.toml・architecture.toml・compat/) は crate::doc が型として読む (行ごとの文字列の処理で読まない)",
    check: typed_ledgers,
    breaks: &[raw_lines, raw_literal, own_parser, raw_dir],
};
