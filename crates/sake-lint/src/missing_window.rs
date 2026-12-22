//! 無いウィンドウの答え (ERROR_INVALID_WINDOW_HANDLE) を、既定の IME のウィンドウを断ってから返す約束。
//!
//! 既定の IME のウィンドウ (ImmGetDefaultIMEWnd の答え) は Windows では在るウィンドウだが、sake のウィンドウの表には無い
//! (crates/sake/src/win/user32/ime.rs)。表に無いことだけで ERROR_INVALID_WINDOW_HANDLE を答えると、在るウィンドウを無いと偽る。
//! 失敗の答えは `user32::api::missing` が `ime::not_ime` を通してから作り、他の関数はそれを呼ぶ。
//!
//! 検出しないもの: 最後のエラーを書かずに 0 を返す関数が IME のウィンドウを見分けないこと。

use quote::ToTokens;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// `missing` のあるファイル。
const API_RS: &str = "crates/sake/src/win/user32/api.rs";
/// この失敗を直に答えてよい関数と理由。
const DIRECT: [(&str, &str); 2] = [
    ("missing", "既定の IME のウィンドウを断ってから答える所"),
    ("post_message_a", "在るウィンドウへの、積まずに捨てる番号の答え"),
];

/// 失敗の答えを直に作る関数を集める。
struct Fails<'a> {
    path: &'a str,
    within: String,
    /// `missing` が `not_ime` を呼んだ。
    checked: bool,
    report: &'a mut Report,
}

impl<'ast> Visit<'ast> for Fails<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        let outer = std::mem::replace(&mut self.within, node.sig.ident.to_string());
        syn::visit::visit_item_fn(self, node);
        self.within = outer;
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if self.within == "missing" && node.func.to_token_stream().to_string().ends_with("not_ime") {
            self.checked = true;
        }
        syn::visit::visit_expr_call(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let missing = node.args.first().is_some_and(|arg| arg.to_token_stream().to_string().ends_with("INVALID_WINDOW_HANDLE"));
        if node.method == "fail" && missing && !DIRECT.iter().any(|(name, _)| *name == self.within) {
            let line = syn::spanned::Spanned::span(&node.method).start().line;
            self.report.add(self.path, line, format!("{} が ERROR_INVALID_WINDOW_HANDLE を直に答えている (既定の IME のウィンドウを無いと偽る)。user32::api::missing を使う", self.within));
        }
        syn::visit::visit_expr_method_call(self, node);
    }
}

/// 規則の本体。
pub fn missing_window(repo: &Repo, report: &mut Report) {
    let mut checked = false;
    for (path, text) in repo.under("crates/sake/src/win/", ".rs") {
        if let Ok(file) = report.parsed(text) {
            let mut fails = Fails { path, within: String::new(), checked: false, report };
            fails.visit_file(&file);
            checked |= path == API_RS && fails.checked;
        }
    }
    if !checked {
        report.add(API_RS, 1, "missing が ime::not_ime で既定の IME のウィンドウを断っていない");
    }
}

/// 自己試験: 表に無いことだけで失敗を答える。
pub(crate) fn direct_failure(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/monitors.rs", |text| text.replacen("super::api::missing(ctx, hwnd, 0)", "ctx.fail(crate::win::error::WinError::INVALID_WINDOW_HANDLE, 0)", 1));
}

/// 自己試験: `missing` が IME のウィンドウを断らない。
pub(crate) fn unchecked_missing(repo: &mut Repo) {
    repo.edit(API_RS, |text| text.replacen("super::ime::not_ime(ctx.dll(), hwnd)?;\n    ctx.fail(", "ctx.fail(", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "missing-window",
    kind: crate::Kind::Structure,
    about: "無いウィンドウの ERROR_INVALID_WINDOW_HANDLE は user32::api::missing だけが、表に無い既定の IME のウィンドウを断ってから答える",
    check: missing_window,
    breaks: &[direct_failure, unchecked_missing],
};
