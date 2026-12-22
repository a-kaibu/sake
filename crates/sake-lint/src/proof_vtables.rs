//! 規則 proofs-vtables: 証明は関数の表の実体に触れない。表の静的な値を指すだけで、Kani は表の先の全ての関数を読み、時間も記憶も足りなくなる。

use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;

use crate::{Report, Repo, Rule};

/// 証明のファイルに `vtables` の道筋が無い。
fn proofs_vtables(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/", "proofs.rs") {
        if !path.starts_with("crates/sake-lint/") {
            check(path, text, report);
        }
    }
}

fn check(path: &str, text: &str, report: &mut Report) {
    let Ok(file) = report.parsed(text) else { return };
    let mut lines = Vec::new();
    named(file.into_token_stream(), &mut lines);
    for line in lines {
        report.add(path, line, "証明が関数の表 (vtables) に触れる。表の先の全ての関数を Kani が読む。中身の無い列挙子 (d3d9 の ComKind、d3d8 の Face) を比べる");
    }
}

/// `vtables` という名前の行を `lines` に足す。`assert!` などのマクロの中も見る。
fn named(tokens: TokenStream, lines: &mut Vec<usize>) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => named(group.stream(), lines),
            TokenTree::Ident(ident) if ident == "vtables" => lines.push(ident.span().start().line),
            TokenTree::Ident(_) | TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
}

const TOUCHING: &str = "
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_factory_table() {
    assert!(std::ptr::eq(ComKind::Factory.interface(), &crate::win::d3d9::vtables::IDIRECT3D9));
}
";

/// 自己試験: 工場の種類の表の番地を、表の実体と比べる証明を足す。
fn touching(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3d9/object/proofs.rs", TOUCHING);
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "proofs-vtables",
    kind: crate::Kind::Structure,
    about: "Kani の証明 (proofs.rs) は関数の表の実体 (vtables) に触れない (表の先の全ての関数を読んで上限の時間を超える)",
    check: proofs_vtables,
    breaks: &[touching],
};

#[cfg(test)]
mod tests {
    use super::{TOUCHING, check};
    use crate::Report;

    /// 表の実体の道筋は見つけ、種類の比べ方は見つけない。
    #[test]
    fn only_a_path_through_the_vtables_is_found() {
        for (text, found) in [
            (TOUCHING.to_owned(), 1),
            ("use crate::win::d3d9::vtables;\n".to_owned(), 1),
            (TOUCHING.replace("std::ptr::eq(ComKind::Factory.interface(), &crate::win::d3d9::vtables::IDIRECT3D9)", "Kind::Factory.com_kind() == ComKind::Factory"), 0),
        ] {
            let mut report = Report::new("proofs-vtables");
            check("proofs.rs", &text, &mut report);
            assert_eq!(report.findings.len(), found, "{text}");
        }
    }
}
