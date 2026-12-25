//! 処理の関数の文脈 `Ctx` からプロセス全体を借りる口 (`Ctx::whole`・`Ctx::view`) は、文脈を定義する
//! win/ctx.rs と DLL ごとの境界のファイル win/<DLL>/needs.rs の中だけで呼ぶ (構造レビュー 86fb192 P0-1)。
//!
//! 文脈は自分の DLL の状態と核だけを貸す。他の DLL の状態に触れる処理をどこにでも書けると、`Windows` を
//! 丸ごと渡していた神の構造体に戻る。他の DLL に頼むことは needs.rs の関数に名前を付けて置き、その一覧が
//! DLL の間の境界になる。

use quote::ToTokens;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 文脈を定義するファイル。
const CTX_RS: &str = "crates/sake/src/win/ctx.rs";
/// DLL のディレクトリの上。
const WIN: &str = "crates/sake/src/win/";
/// プロセス全体を借りる文脈の口。
const WHOLE: [&str; 2] = ["whole", "view"];

/// `path` が win/ctx.rs か win/<DLL>/needs.rs か。
fn allowed(path: &str) -> bool {
    path == CTX_RS || path.strip_prefix(WIN).and_then(|rest| rest.strip_suffix("/needs.rs")).is_some_and(|dll| !dll.is_empty() && !dll.contains('/'))
}

/// 引数の無い `whole()`・`view()` の呼び出しを探す。
struct Calls<'r> {
    /// 見ているファイル。
    path: &'r str,
    /// 違反の報告。
    report: &'r mut Report,
}

impl<'ast> Visit<'ast> for Calls<'_> {
    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let name = node.method.to_string();
        if node.args.is_empty() && WHOLE.contains(&name.as_str()) {
            let line = syn::spanned::Spanned::span(&node.method).start().line;
            let receiver = node.receiver.to_token_stream().to_string();
            self.report.add(self.path, line, format!("{receiver}.{name}() でプロセス全体を借りている (他の DLL に頼むことは win/<DLL>/needs.rs の関数に置く)"));
        }
        syn::visit::visit_expr_method_call(self, node);
    }
}

/// プロセス全体を借りる文脈の口は win/ctx.rs と win/<DLL>/needs.rs の中だけで呼ぶ。
pub fn ctx_needs(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        if allowed(path) {
            continue;
        }
        match report.parsed(text) {
            Ok(file) => Calls { path, report }.visit_file(&file),
            Err(error) => report.add(path, error.span().start().line, format!("構文木に読めない: {error}")),
        }
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "ctx-needs",
    kind: crate::Kind::Structure,
    about: "処理の関数の文脈からプロセス全体を借りる口 (Ctx::whole・Ctx::view) は win/ctx.rs と win/<DLL>/needs.rs の中だけで呼ぶ (他の DLL に頼むことは needs.rs の関数に名前を付けて置く)",
    check: ctx_needs,
    breaks: &[
        // 処理の関数が他の DLL の状態を直に読む。
        |repo| {
            repo.edit("crates/sake/src/win/winmm/timer.rs", |text| {
                text.replacen("    let timers = &mut ctx.dll_mut().timers;\n", "    let _ = ctx.view().user32.window(0);\n    let timers = &mut ctx.dll_mut().timers;\n", 1)
            });
        },
        // 処理の関数がプロセス全体を変えるために借りる。
        |repo| repo.edit("crates/sake/src/win/winmm/api.rs", |text| text.replacen("    let thread = ctx.thread();\n", "    let thread = ctx.thread();\n    let _ = ctx.whole();\n", 1)),
        // needs.rs を DLL の下のさらに下に置いて口を使う。
        |repo| repo.edit("crates/sake/src/win/winmm/device/needs.rs", |_| "fn f(ctx: &mut Ctx) { let _ = ctx.whole(); }\n".to_owned()),
    ],
};
