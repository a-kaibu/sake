//! ヒープのハンドルは `check` で見分ける (HeapCreate の作ったヒープ)。
//!
//! 前の sake は `HeapAlloc` などがプロセスのヒープのハンドルだけを受け、MSVC の C 実行時ライブラリが起動で
//! `HeapCreate` したヒープへの確保で止まった。ハンドルを引数に取るヒープの関数 (引数の並びに `heap` を持つ関数) は
//! どれも `check` でハンドルを [`Which`] にしてから使い、プロセスのヒープのハンドル `PROCESS_HEAP` を名指すのは
//! `check` と、それを返す `get_process_heap` だけにする。作ったヒープを一つの関数が見落とすと、その関数だけが
//! プロセスのヒープと取り違えるか止まる。
//!
//! 意味は試験 `sake::heapcreate heapcreate::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// ヒープの関数の所。
const HEAP: &str = "crates/sake/src/win/heap.rs";
/// ハンドルを見分ける関数。
const CHECK: &str = "check";
/// 作ったヒープだけを受ける (プロセスのヒープも見分けて止める) HeapDestroy。作ったヒープの覚えを直に引く。
const DESTROY: &str = "heap_destroy";
/// プロセスのヒープのハンドルを名指してよい関数。
const NAMES_PROCESS: [&str; 2] = [CHECK, "get_process_heap"];

/// 一つの関数の本体が `check` を呼ぶか、`PROCESS_HEAP` を名指す行。
#[derive(Default)]
struct Uses {
    /// `check` を呼ぶ。
    checked: bool,
    /// `PROCESS_HEAP` を名指した行。
    process: Vec<usize>,
}

impl<'ast> Visit<'ast> for Uses {
    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*node.func
            && path.path.is_ident(CHECK)
        {
            self.checked = true;
        }
        syn::visit::visit_expr_call(self, node);
    }

    fn visit_path(&mut self, node: &'ast syn::Path) {
        if node.segments.last().is_some_and(|last| last.ident == "PROCESS_HEAP") {
            self.process.push(node.segments.span_start_line());
        }
        syn::visit::visit_path(self, node);
    }
}

/// ファイルの関数 (自由関数と impl の中) ごとの (名前, 署名, 本体の使い方)。
fn each_function(file: &syn::File) -> Vec<(String, &syn::Signature, Uses)> {
    let uses = |block: &syn::Block| {
        let mut uses = Uses::default();
        uses.visit_block(block);
        uses
    };
    let mut found = Vec::new();
    for item in &file.items {
        if let syn::Item::Fn(function) = item {
            found.push((function.sig.ident.to_string(), &function.sig, uses(&function.block)));
        }
        if let syn::Item::Impl(block) = item {
            for inner in &block.items {
                if let syn::ImplItem::Fn(function) = inner {
                    found.push((function.sig.ident.to_string(), &function.sig, uses(&function.block)));
                }
            }
        }
    }
    found
}

/// 区切りの並びの最初の行。
trait StartLine {
    /// 最初の行 (空なら 1)。
    fn span_start_line(&self) -> usize;
}

impl<T: syn::spanned::Spanned, P> StartLine for syn::punctuated::Punctuated<T, P> {
    fn span_start_line(&self) -> usize {
        self.first().map_or(1, |first| first.span().start().line)
    }
}

/// 引数の並び (`[heap, flags, ..]: [u32; N]`) に `heap` を持つか。
fn takes_handle(sig: &syn::Signature) -> bool {
    sig.inputs.iter().any(|input| {
        let syn::FnArg::Typed(typed) = input else { return false };
        let syn::Pat::Slice(slice) = &*typed.pat else { return false };
        slice.elems.iter().any(|elem| matches!(elem, syn::Pat::Ident(ident) if ident.ident == "heap"))
    })
}

/// ヒープのハンドルを取る関数は `check` を呼び、`PROCESS_HEAP` は `check` と `get_process_heap` だけが名指す。
pub fn heap_handles_checked(repo: &Repo, report: &mut Report) {
    if !repo.has(HEAP) {
        report.add(HEAP, 1, "ヒープの関数の所が無い");
        return;
    }
    let Ok(file) = syn::parse_file(repo.text(HEAP)) else {
        report.add(HEAP, 1, "Rust として読めない");
        return;
    };
    let mut handles = 0usize;
    for (name, sig, uses) in each_function(&file) {
        if takes_handle(sig) {
            handles = handles.saturating_add(1);
            if name != DESTROY && !uses.checked {
                report.add(HEAP, sig.ident.span().start().line, format!("{name} がヒープのハンドルを {CHECK} で見分けていない (HeapCreate の作ったヒープを見落とす)"));
            }
        }
        if !NAMES_PROCESS.contains(&name.as_str()) {
            for line in uses.process {
                report.add(HEAP, line, format!("{name} がプロセスのヒープのハンドルを名指している ({CHECK} の返す Which で見分ける)"));
            }
        }
    }
    if handles == 0 {
        report.add(HEAP, 1, "ヒープのハンドルを取る関数が無い (引数の並びの名前 `heap` を変えたなら規則も変える)");
    }
}

/// 自己試験: HeapAlloc がハンドルを見分けずにプロセスのヒープへ確保する。
pub(crate) fn alloc_without_check(repo: &mut Repo) {
    repo.edit(HEAP, |text| text.replacen("    let which = match check(win, env, at, \"HeapAlloc\", heap, flags)? {\n        Ok(which) => which,\n        Err(reply) => return Ok(reply),\n    };\n", "    let which = Which::Process;\n", 1));
}

/// 自己試験: HeapSize がプロセスのヒープのハンドルを直に比べる。
pub(crate) fn size_compares_process(repo: &mut Repo) {
    repo.edit(HEAP, |text| text.replacen("    let which = match check(win, env, at, API, heap, flags)? {\n        Ok(which) => which,\n        Err(reply) => return Ok(reply),\n    };\n    let size = ", "    let which = match check(win, env, at, API, heap, flags)? {\n        Ok(which) => which,\n        Err(reply) => return Ok(reply),\n    };\n    if heap == PROCESS_HEAP {\n        return Ok(Reply::Return(0));\n    }\n    let size = ", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "heap-handles-checked",
    about: "ヒープのハンドルを取る関数は check で作ったヒープとプロセスのヒープを見分け、PROCESS_HEAP を名指すのは check と get_process_heap だけ",
    check: heap_handles_checked,
    breaks: &[alloc_without_check, size_compares_process],
};
