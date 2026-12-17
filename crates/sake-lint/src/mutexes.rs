//! mutex のハンドルは数え、最後のハンドルで名前も消す。
//!
//! 前の sake は mutex 一つにハンドル一つと決めて、CloseHandle で mutex を消していた。名前つきの mutex では
//! 同じ mutex を `CreateMutexA` と `OpenMutexA` が何度も開き、一つを閉じても他のハンドルで使える (guest/namedmutex.golden)。
//! そこで mutex.rs の関数は、mutex のハンドルを表に入れたら `opened` で数えるか、ハンドルの数を持つ `Mutex` を作り、
//! mutex を表から外すなら名前の表からも外す。
//!
//! 意味は試験 `sake::namedmutex namedmutex::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// mutex の所。
const MUTEX: &str = "crates/sake/src/win/mutex.rs";

/// 式がフィールド `name` (`x.name`) か。
fn field_named(expr: &syn::Expr, name: &str) -> bool {
    matches!(expr, syn::Expr::Field(field) if matches!(&field.member, syn::Member::Named(ident) if ident == name))
}

/// 式が `Object::Mutex(..)` か。
fn mutex_object(expr: &syn::Expr) -> bool {
    if let syn::Expr::Call(call) = expr
        && let syn::Expr::Path(path) = &*call.func
    {
        let names: Vec<String> = path.path.segments.iter().map(|segment| segment.ident.to_string()).collect();
        return names == ["Object", "Mutex"];
    }
    false
}

/// 一つの関数の本体で見たもの。
#[derive(Default)]
struct Uses {
    /// `handles.insert(Object::Mutex(..))` の行。
    inserted: Vec<usize>,
    /// `.opened(..)` を呼ぶ所の数と、`handles` のフィールドを持つ `Mutex { .. }` を作る所の数。
    counted: usize,
    /// `table.remove(..)` の行。
    removed: Vec<usize>,
    /// `names.remove(..)` を呼ぶ。
    unnamed: bool,
}

impl<'ast> Visit<'ast> for Uses {
    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let line = node.method.span().start().line;
        if node.method == "insert" && field_named(&node.receiver, "handles") && node.args.iter().any(mutex_object) {
            self.inserted.push(line);
        }
        if node.method == "opened" {
            self.counted = self.counted.saturating_add(1);
        }
        if node.method == "remove" && field_named(&node.receiver, "table") {
            self.removed.push(line);
        }
        if node.method == "remove" && field_named(&node.receiver, "names") {
            self.unnamed = true;
        }
        syn::visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_struct(&mut self, node: &'ast syn::ExprStruct) {
        if node.path.is_ident("Mutex") && node.fields.iter().any(|field| matches!(&field.member, syn::Member::Named(ident) if ident == "handles")) {
            self.counted = self.counted.saturating_add(1);
        }
        syn::visit::visit_expr_struct(self, node);
    }
}

/// mutex.rs の関数は mutex のハンドルを表に入れる所ごとに数え (入れる所の数が `opened` と数を持つ `Mutex` を作る所の数を超えない)、mutex を表から外すなら名前も外す。
pub fn mutex_handles(repo: &Repo, report: &mut Report) {
    let Ok(file) = syn::parse_file(repo.text(MUTEX)) else {
        report.add(MUTEX, 1, "Rust として読めない");
        return;
    };
    for item in &file.items {
        let syn::Item::Fn(function) = item else { continue };
        let mut uses = Uses::default();
        uses.visit_block(&function.block);
        let name = function.sig.ident.to_string();
        if uses.inserted.len() > uses.counted {
            for line in uses.inserted.iter().skip(uses.counted) {
                report.add(MUTEX, *line, format!("{name} が mutex のハンドルを表に入れたのに opened で数えていない (名前つきの mutex は何度も開く)"));
            }
        }
        if !uses.unnamed {
            for line in &uses.removed {
                report.add(MUTEX, *line, format!("{name} が mutex を表から外すのに名前の表から外していない"));
            }
        }
    }
}

/// 自己試験: 同じ名前の CreateMutexA がハンドルを数えない。
pub(crate) fn uncounted(repo: &mut Repo) {
    repo.edit(MUTEX, |text| text.replacen("        win.mutexes.opened(key)?;\n        win.set_last_error(env, at.thread, WinError::ALREADY_EXISTS)?;\n", "        win.set_last_error(env, at.thread, WinError::ALREADY_EXISTS)?;\n", 1));
}

/// 自己試験: 前の sake のように、閉じた mutex の名前を残す。
pub(crate) fn name_kept(repo: &mut Repo) {
    repo.edit(MUTEX, |text| {
        text.replacen(
            "    if let Some(mutex) = win.mutexes.table.remove(&key)\n        && let Some(name) = mutex.name\n    {\n        win.mutexes.names.remove(&name);\n    }\n",
            "    win.mutexes.table.remove(&key);\n",
            1,
        )
    });
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "mutex-handles",
    kind: crate::Kind::Pin,
    about: "mutex のハンドルは opened で数え (名前つきの mutex は何度も開く)、mutex を表から外すなら名前の表からも外す",
    check: mutex_handles,
    breaks: &[uncounted, name_kept],
};
