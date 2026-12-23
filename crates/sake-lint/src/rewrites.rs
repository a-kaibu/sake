//! 簡約の書き換えは z3 で確かめる。
//!
//! sake-ssa の簡約 (`simplify.rs` と `simplify/` の下の `impl Table`) で値を別の値に取り替える関数 (`Option<Value>` を返す) は、
//! 契約の `@test` に、簡約の前後の同値を z3 に問う試験 (tests/ssa/words.rs の関数) を一つ以上挙げる。無作為な
//! ブロックや持ち上げの試験は、書き換えの当てはまる形 (シフトの量が 31、溢れる境目) を生まないことがあり、
//! 当てはまらない書き換えの誤りを見逃す。

use crate::{Repo, Report, Rule};

/// 簡約の表。
const SIMPLIFY: &str = "crates/sake-ssa/src/simplify.rs";
/// 同値を z3 に問う試験。
const PROOFS: &str = "crates/sake-ssa/tests/ssa/words.rs";

/// 文書の `@test(名前)` の名前。
fn tests_named(docs: &str) -> Vec<String> {
    docs.split("@test(").skip(1).filter_map(|rest| rest.split(')').next()).map(|name| name.rsplit(' ').next().unwrap_or("").rsplit("::").next().unwrap_or("").to_owned()).collect()
}

/// 属性の文書を一つの文字列に。
fn docs_of(attrs: &[syn::Attribute]) -> String {
    let mut docs = String::new();
    for attr in attrs {
        if attr.path().is_ident("doc")
            && let syn::Meta::NameValue(pair) = &attr.meta
            && let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. }) = &pair.value
        {
            docs.push_str(&text.value());
            docs.push('\n');
        }
    }
    docs
}

/// 簡約の表の書き換えのあるファイル: simplify.rs と、その下の module (試験を除く)。
fn simplify_files(repo: &Repo) -> Vec<(&str, &str)> {
    let mut files = vec![(SIMPLIFY, repo.text(SIMPLIFY))];
    files.extend(repo.under("crates/sake-ssa/src/simplify/", ".rs").filter(|(path, _)| !path.ends_with("/tests.rs")));
    files
}

/// 値を取り替える関数が、z3 の試験を契約に挙げる。
pub fn rewrites_proved(repo: &Repo, report: &mut Report) {
    let Ok(proofs) = syn::parse_file(repo.text(PROOFS)) else {
        report.add(PROOFS, 1, "Rust として読めない");
        return;
    };
    let proved: Vec<String> = proofs.items.iter().filter_map(|item| if let syn::Item::Fn(function) = item { Some(function.sig.ident.to_string()) } else { None }).collect();
    let mut seen = 0usize;
    for (path, text) in simplify_files(repo) {
        let Ok(file) = syn::parse_file(text) else {
            report.add(path, 1, "Rust として読めない");
            continue;
        };
        for item in &file.items {
            let syn::Item::Impl(block) = item else { continue };
            if !matches!(&*block.self_ty, syn::Type::Path(ty) if ty.path.segments.last().is_some_and(|segment| segment.ident == "Table")) {
                continue;
            }
            for inner in &block.items {
                let syn::ImplItem::Fn(function) = inner else { continue };
                let syn::ReturnType::Type(_, ty) = &function.sig.output else { continue };
                if quote::ToTokens::to_token_stream(ty).to_string().replace(' ', "") != "Option<Value>" {
                    continue;
                }
                seen = seen.wrapping_add(1);
                let named = tests_named(&docs_of(&function.attrs));
                if !named.iter().any(|name| proved.contains(name)) {
                    let line = function.sig.ident.span().start().line;
                    report.add(path, line, format!("書き換え {} の契約が {PROOFS} の試験を @test に挙げていない (簡約の前後を z3 で確かめる試験を足す)", function.sig.ident));
                }
            }
        }
    }
    if seen == 0 {
        report.add(SIMPLIFY, 1, "impl Table に Option<Value> を返す書き換えが見つからない (規則の前提が変わった)");
    }
}

/// 自己試験: 足した書き換えの契約が試験を挙げない。
pub(crate) fn unproved_rewrite(repo: &mut Repo) {
    repo.edit(SIMPLIFY, |text| text.replacen("同じ値 `y` @test(shifts_undone_by_a_right_shift_disappear_only_when_nothing_overflows)", "同じ値 `y`", 1));
}

/// 自己試験: 書き換えの契約が z3 を使わない試験だけを挙げる。
pub(crate) fn rewrite_proved_elsewhere(repo: &mut Repo) {
    repo.edit(SIMPLIFY, |text| text.replacen("同じ値 @test(shifts_undone_by_a_right_shift_disappear_only_when_nothing_overflows)", "同じ値 @test(a_branch_on_fresh_flags_reads_the_comparison_directly)", 1));
}

/// 自己試験: simplify の下の module の書き換えの契約が試験を挙げない。
pub(crate) fn unproved_module_rewrite(repo: &mut Repo) {
    repo.edit("crates/sake-ssa/src/simplify/divide.rs", |text| text.replacen("溢れの判定は 0 @test(constant_divisions_become_multiplications)", "溢れの判定は 0", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "rewrites-proved",
    kind: crate::Kind::Ledger,
    about: "sake-ssa の簡約で値を取り替える関数 (simplify.rs と simplify/ の impl Table の Option<Value> を返す fn) は、簡約の前後を z3 で確かめる tests/ssa/words.rs の試験を契約の @test に挙げる",
    check: rewrites_proved,
    breaks: &[unproved_rewrite, rewrite_proved_elsewhere, unproved_module_rewrite],
};
