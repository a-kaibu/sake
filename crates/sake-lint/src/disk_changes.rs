//! 記憶域の名前か中身を変える win/ の関数は、変化を見張る通知へ伝える (`notify::` の関数を呼ぶ)。
//!
//! 伝えなければ、`FindFirstChangeNotificationA` で待つゲストが Windows では起きるのに sake では待ち続ける。変えた後で
//! 伝える変化の種類は操作ごとに違い (guest/chgkinds.golden)、ホストの記憶域の口 (`Namespace`) は通知の表を知らないので、
//! 型では囲えない。書き込みと長さの変更は `Files::close`・`Files::resize` が返す `Written` (must_use) が伝え忘れを止める。

use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// ゲストが動き出す前の Windows に在るものを作るだけで、変化として見えない関数 (ファイル, 関数)。
const UNSEEN: [(&str, &str); 1] = [("crates/sake/src/win/kernel32/folders.rs", "system_directories")];

/// 一つの関数の本体の、記憶域を変える呼び出しの行と、通知の関数を呼ぶか。
#[derive(Default)]
struct Body {
    changes: Vec<usize>,
    notes: bool,
}

/// 式の最後の名前 (`ctx.env().host` は `host`)。
fn last_name(expr: &syn::Expr) -> Option<String> {
    if let syn::Expr::Field(syn::ExprField { member: syn::Member::Named(name), .. }) = expr {
        Some(name.to_string())
    } else if let syn::Expr::Path(path) = expr {
        path.path.segments.last().map(|segment| segment.ident.to_string())
    } else {
        None
    }
}

/// 開き方 `how` が、作らず切り詰めないと書いてあるか。式で決まる開き方は、変えうるものとする。
fn only_opens(how: &syn::Expr) -> bool {
    let syn::Expr::Struct(how) = how else { return false };
    let field = |name: &str| how.fields.iter().find(|field| matches!(&field.member, syn::Member::Named(member) if member == name)).map(|field| &field.expr);
    let never = matches!(field("create"), Some(syn::Expr::Path(path)) if path.path.segments.last().is_some_and(|segment| segment.ident == "Never"));
    let keeps = matches!(field("truncate"), Some(syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Bool(truncate), .. })) if !truncate.value);
    never && keeps
}

impl<'ast> Visit<'ast> for Body {
    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let receiver = last_name(&node.receiver);
        let changes = match (receiver.as_deref(), node.method.to_string().as_str()) {
            (Some("host"), "change" | "relocate") | (Some("files"), "mark") => true,
            (Some("host"), "open") => !node.args.iter().nth(1).is_some_and(only_opens),
            _ => false,
        };
        if changes {
            self.changes.push(node.method.span().start().line);
        }
        syn::visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*node.func {
            let names: Vec<String> = path.path.segments.iter().map(|segment| segment.ident.to_string()).collect();
            // 変える前の長さを調べる length_before は、何も伝えない。
            self.notes |= matches!(names.as_slice(), [.., module, name] if module == "notify" && name != "length_before");
        }
        syn::visit::visit_expr_call(self, node);
    }
}

/// ファイルの関数を一つずつ確かめる。
struct Functions<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl Functions<'_> {
    fn check(&mut self, sig: &syn::Signature, block: &syn::Block) {
        let mut body = Body::default();
        body.visit_block(block);
        if body.notes || UNSEEN.iter().any(|(path, name)| *path == self.path && sig.ident == name) {
            return;
        }
        for line in body.changes {
            self.report.add(self.path, line, format!("{} が記憶域を変えて、見張る通知へ伝えていない (kernel32::notify の created・removed・renamed・copied・changed のどれかを呼ぶ)", sig.ident));
        }
    }
}

impl<'ast> Visit<'ast> for Functions<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.check(&node.sig, &node.block);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.check(&node.sig, &node.block);
    }
}

/// win/ で記憶域を変える関数は、変化を通知へ伝える。
pub fn disk_changes_noted(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/win/", ".rs") {
        match report.parsed(text) {
            Ok(file) => Functions { path, report }.visit_file(&file),
            Err(error) => report.add(path, error.span().start().line, format!("構文木に読めない: {error}")),
        }
    }
}

/// 自己試験: 名前を移した変化を伝えない。
pub(crate) fn silent_move(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/relocate.rs", |text| text.replacen("            notify::renamed(core, env, (folded_from, folded_to), kind, replaced, archived)?;\n", "", 1));
}

/// 自己試験: 一時のファイルを作った変化を伝えない。
pub(crate) fn silent_create(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/tempname.rs", |text| text.replacen("                    notify::created(core, env, &file.folded(), Kinds::FILE_NAME, Kinds::NONE)?;\n", "", 1));
}

/// 自己試験: 読むだけの開き方を、切り詰める開き方にする。
pub(crate) fn silent_truncate(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/version/fileversion.rs", |text| text.replacen("create: Create::Never, truncate: false", "create: Create::Never, truncate: true", 1));
}

/// 自己試験: 通知を伝えない所で属性を変える。
pub(crate) fn silent_mark(repo: &mut Repo) {
    repo.append("crates/sake/src/win/kernel32/tempname.rs", "\n/// 印を付ける。\npub(super) fn marked(core: &mut crate::win::Core, path: crate::host::FoldedPath, marks: crate::svc::attributes::Marks) {\n    core.files.mark(path, marks);\n}\n");
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "disk-changes-noted",
    kind: crate::Kind::Structure,
    about: "win/ で記憶域の名前・中身・属性を変える関数は kernel32::notify の関数で変化を伝える (FindFirstChangeNotificationA で待つゲストが起きる)",
    check: disk_changes_noted,
    breaks: &[silent_move, silent_create, silent_truncate, silent_mark],
};
