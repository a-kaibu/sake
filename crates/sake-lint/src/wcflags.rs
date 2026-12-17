//! WideCharToMultiByte のフラグは codepage/flags.rs の `flags::read` で読み、似た文字に置き換えるかは
//! `WcFlags::best_fit` で列を確かめてから得る。
//!
//! 前の sake は WC_COMPOSITECHECK (0x200・0x600) をフラグ無しと同じに扱い、基底の文字と結合する記号の組を合成する
//! 実機と違う列を返しえた。`WcFlags` のフィールドは flags.rs の外から読めないので、`best_fit` を通さずに置き換えを
//! 決めるには、wide_char_to_multi_byte がフラグの数を直に `match` するしかない。それを止める。
//!
//! 意味は試験 `sake::compcheck compcheck::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// WideCharToMultiByte の所。
const CODEPAGE: &str = "crates/sake/src/win/codepage/mod.rs";
/// WideCharToMultiByte の関数。
const FUNCTION: &str = "wide_char_to_multi_byte";

/// 関数の本体が `flags::read` と `best_fit` を呼ぶか、`flags` を直に `match` するか。
#[derive(Default)]
struct Uses {
    read: bool,
    best_fit: bool,
    matched: Vec<usize>,
}

impl<'ast> Visit<'ast> for Uses {
    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*node.func {
            let names: Vec<String> = path.path.segments.iter().map(|segment| segment.ident.to_string()).collect();
            if names == ["flags", "read"] {
                self.read = true;
            }
        }
        syn::visit::visit_expr_call(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        if node.method == "best_fit" {
            self.best_fit = true;
        }
        syn::visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_match(&mut self, node: &'ast syn::ExprMatch) {
        if let syn::Expr::Path(path) = &*node.expr
            && path.path.is_ident("flags")
        {
            self.matched.push(node.match_token.span.start().line);
        }
        syn::visit::visit_expr_match(self, node);
    }
}

/// wide_char_to_multi_byte はフラグを flags::read で読み、best_fit で置き換えを決め、フラグを直に match しない。
pub fn wc_flags_read(repo: &Repo, report: &mut Report) {
    let Ok(file) = syn::parse_file(repo.text(CODEPAGE)) else {
        report.add(CODEPAGE, 1, "Rust として読めない");
        return;
    };
    let Some(function) = file.items.iter().find_map(|item| if let syn::Item::Fn(function) = item && function.sig.ident == FUNCTION { Some(function) } else { None }) else {
        report.add(CODEPAGE, 1, format!("{FUNCTION} が無い"));
        return;
    };
    let mut uses = Uses::default();
    uses.visit_block(&function.block);
    let line = function.sig.ident.span().start().line;
    if !uses.read {
        report.add(CODEPAGE, line, format!("{FUNCTION} がフラグを flags::read で読んでいない"));
    }
    if !uses.best_fit {
        report.add(CODEPAGE, line, format!("{FUNCTION} が置き換えを WcFlags::best_fit で決めていない (WC_COMPOSITECHECK の列を確かめない)"));
    }
    for line in uses.matched {
        report.add(CODEPAGE, line, format!("{FUNCTION} がフラグの数を直に match している (flags::read で読む)"));
    }
}

/// 自己試験: 前の sake のように、フラグを直に match して WC_COMPOSITECHECK をフラグ無しと同じにする。
pub(crate) fn matched_directly(repo: &mut Repo) {
    repo.edit(CODEPAGE, |text| {
        text.replacen(
            "    let Some(flags) = flags::read(API, flags)? else {\n        return win.fail(env, at.thread, WinError::INVALID_FLAGS, 0);\n    };\n",
            "    let best_fit = match flags {\n        0 | 0x200 => true,\n        _ => return win.fail(env, at.thread, WinError::INVALID_FLAGS, 0),\n    };\n",
            1,
        )
        .replacen("    let best_fit = flags.best_fit(API, &units)?;\n", "", 1)
    });
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "wc-flags-read",
    kind: crate::Kind::Pin,
    about: "WideCharToMultiByte のフラグは flags::read で読み、置き換えは WC_COMPOSITECHECK の列を確かめる WcFlags::best_fit で決める",
    check: wc_flags_read,
    breaks: &[matched_directly],
};
