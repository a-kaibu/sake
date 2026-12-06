//! ゲストのファイルの名前は現在のディレクトリから読む。
//!
//! 前の sake は現在のディレクトリを `C:\` に決めて、相対名を全て根から読み、`C:名前` を扱わなかった。
//! SetCurrentDirectoryA で移った後の相対名は移った先から読まれる (guest/curdir.golden の sub.*)。
//! `path::resolve` と `path::full_name` は現在のディレクトリを引数に取るので、crates/sake/src の呼び出しは
//! どれも `&win.current_dir` を渡す (根を作って渡さない)。現在のディレクトリを書き換えるのは
//! SetCurrentDirectoryA (`set_current_directory_a`) だけ。
//!
//! 意味は試験 `sake::curdir curdir::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use syn::spanned::Spanned;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 名前を読む所。
const FOLDERS: &str = "crates/sake/src/win/folders.rs";
/// 現在のディレクトリを書き換えてよい関数。
const SETTER: &str = "set_current_directory_a";

/// 一つのファイルで見た違反 (行と説明)。
#[derive(Default)]
struct Uses {
    function: String,
    found: Vec<(usize, String)>,
}

/// 式が `&win.current_dir` か。
fn current(expr: &syn::Expr) -> bool {
    if let syn::Expr::Reference(reference) = expr
        && let syn::Expr::Field(field) = &*reference.expr
        && let syn::Member::Named(name) = &field.member
        && name == "current_dir"
        && let syn::Expr::Path(base) = &*field.base
    {
        return base.path.is_ident("win");
    }
    false
}

impl<'ast> Visit<'ast> for Uses {
    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*node.func
            && let Some(last) = path.path.segments.last()
            && (last.ident == "resolve" || last.ident == "full_name")
            && !node.args.iter().nth(2).is_some_and(current)
        {
            self.found.push((last.ident.span().start().line, format!("{} に現在のディレクトリ (&win.current_dir) を渡していない", last.ident)));
        }
        syn::visit::visit_expr_call(self, node);
    }

    fn visit_expr_assign(&mut self, node: &'ast syn::ExprAssign) {
        if let syn::Expr::Field(field) = &*node.left
            && let syn::Member::Named(name) = &field.member
            && name == "current_dir"
            && self.function != SETTER
        {
            self.found.push((node.span().start().line, format!("{} が現在のディレクトリを書き換えている ({SETTER} だけが移る)", self.function)));
        }
        syn::visit::visit_expr_assign(self, node);
    }
}

/// crates/sake/src の resolve・full_name は現在のディレクトリから読み、現在のディレクトリは SetCurrentDirectoryA だけが変える。
pub fn current_dir(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        // 他の `resolve` (レジストリのキー) と分けるため、path の resolve・full_name を使うファイルだけを見る。
        if !text.lines().any(|line| line.starts_with("use ") && line.contains("path::") && (line.contains("resolve") || line.contains("full_name"))) {
            continue;
        }
        let Ok(file) = syn::parse_file(text) else {
            report.add(path, 1, "Rust として読めない");
            continue;
        };
        let mut uses = Uses::default();
        let methods = file.items.iter().filter_map(|item| if let syn::Item::Impl(block) = item { Some(&block.items) } else { None }).flatten();
        let bodies = file
            .items
            .iter()
            .filter_map(|item| if let syn::Item::Fn(function) = item { Some((&function.sig, &*function.block)) } else { None })
            .chain(methods.filter_map(|item| if let syn::ImplItem::Fn(method) = item { Some((&method.sig, &method.block)) } else { None }));
        for (signature, body) in bodies {
            uses.function = signature.ident.to_string();
            uses.visit_block(body);
        }
        for (line, message) in uses.found {
            report.add(path, line, message);
        }
    }
}

/// 自己試験: 前の sake のように、GetFullPathNameA が根から読む。
pub(crate) fn from_root(repo: &mut Repo) {
    repo.edit(FOLDERS, |text| text.replacen("full_name(&text, win.code_page, &win.current_dir)", "full_name(&text, win.code_page, &HostPath::new(Vec::new()))", 1));
}

/// 自己試験: 他の関数が現在のディレクトリを書き換える。
pub(crate) fn moved_elsewhere(repo: &mut Repo) {
    repo.edit(FOLDERS, |text| text.replacen("    if matches!(change, Change::RemoveDirectory) && path.folded()", "    win.current_dir = path.clone();\n    if matches!(change, Change::RemoveDirectory) && path.folded()", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "current-dir",
    about: "ゲストの名前は現在のディレクトリ (&win.current_dir) から読み (resolve・full_name)、現在のディレクトリは SetCurrentDirectoryA だけが変える",
    check: current_dir,
    breaks: &[from_root, moved_elsewhere],
};
