//! 段ごとの命令の数の約束 (構文木で確かめる)。
//!
//! 一回の呼び出しの中で、つないだブロックの段 (基本・最適化) は混ざる。最適化の段の命令の数
//! (`Stats::optimized_steps`) は、実行器が返す `Called::optimized_steps` (命令を実行したブロックが
//! 状態の記憶の OPTIMIZED_STEPS へ足した数) だけから数え、呼び出しを始めたブロックの段で `steps` を
//! まとめて足さない (レビュー c874c9f §1.5)。ブロックの出口は自分の段の欄だけへ足す (基本の段は
//! BASELINE_STEPS、最適化の段は OPTIMIZED_STEPS)。全ての命令の数は二つの和で、二つの欄へ足すと
//! 二重に数えるうえ、出口ごとのコードが大きくなる (性能のゲートの wasm_bytes)。

use syn::spanned::Spanned;
use syn::visit::Visit;

use crate::{Repo, Report};

/// 規則の説明。
pub(crate) const ABOUT: &str = "最適化の段の命令の数は、命令を実行したブロックの段で数える (実行器が返す数だけから足し、ブロックの出口は自分の段の欄だけへ足す)";
/// 統括。
pub(crate) const DISPATCH_RS: &str = "crates/sake-wasm/src/dispatch.rs";
/// 最適化の段のコードを作る所。
pub(crate) const TIER_RS: &str = "crates/sake-wasm/src/tier.rs";
/// 基本の段のコードを作る所。
pub(crate) const EMIT_RS: &str = "crates/sake-wasm/src/emit.rs";

/// 名前 `field` の欄で、持ち主が `self.stats` でない読み出しを探す。
struct Find<'a> {
    field: &'a str,
    found: bool,
}

impl<'ast> Visit<'ast> for Find<'_> {
    fn visit_expr_field(&mut self, node: &'ast syn::ExprField) {
        if let syn::Member::Named(name) = &node.member
            && name == self.field
            && !is_self_stats(&node.base)
        {
            self.found = true;
        }
        syn::visit::visit_expr_field(self, node);
    }
}

/// 式の中に、名前 `field` の欄の読み出しがあり、その欄の持ち主が `self.stats` でないか。
fn reads_field_of_call(expr: &syn::Expr, field: &str) -> bool {
    let mut find = Find { field, found: false };
    find.visit_expr(expr);
    find.found
}

/// `self.stats` か。
fn is_self_stats(expr: &syn::Expr) -> bool {
    let syn::Expr::Field(field) = expr else { return false };
    matches!(&field.member, syn::Member::Named(name) if name == "stats") && matches!(&*field.base, syn::Expr::Path(path) if path.path.is_ident("self"))
}

/// 左辺が `self.stats.<field>` か。
fn assigns_stat(left: &syn::Expr, field: &str) -> bool {
    let syn::Expr::Field(target) = left else { return false };
    matches!(&target.member, syn::Member::Named(name) if name == field) && is_self_stats(&target.base)
}

/// 統括の中の、`self.stats.optimized_steps` への代入を集める。
struct Assigns {
    /// (行, 右辺が実行器の返した最適化の段の数を読むか)。
    found: Vec<(usize, bool)>,
}

impl<'ast> Visit<'ast> for Assigns {
    fn visit_expr_assign(&mut self, node: &'ast syn::ExprAssign) {
        if assigns_stat(&node.left, "optimized_steps") {
            self.found.push((node.span().start().line, reads_field_of_call(&node.right, "optimized_steps")));
        }
        syn::visit::visit_expr_assign(self, node);
    }

    fn visit_expr_binary(&mut self, node: &'ast syn::ExprBinary) {
        if matches!(node.op, syn::BinOp::AddAssign(_)) && assigns_stat(&node.left, "optimized_steps") {
            self.found.push((node.span().start().line, reads_field_of_call(&node.right, "optimized_steps")));
        }
        syn::visit::visit_expr_binary(self, node);
    }
}

/// `add_steps(.., Counter::<名前>, ..)` の呼び出しの、段の欄の名前と行を順に集める。
struct Counters {
    found: Vec<(usize, String)>,
}

impl<'ast> Visit<'ast> for Counters {
    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        let callee = matches!(&*node.func, syn::Expr::Path(path) if path.path.segments.last().is_some_and(|last| last.ident == "add_steps"));
        if callee {
            let counter = node.args.iter().nth(1).and_then(|arg| if let syn::Expr::Path(path) = arg { path.path.segments.last().map(|last| last.ident.to_string()) } else { None });
            self.found.push((node.span().start().line, counter.unwrap_or_default()));
        }
        syn::visit::visit_expr_call(self, node);
    }
}

/// 最適化の段の命令の数は、実行したブロックの段で数える。
pub fn tier_steps(repo: &Repo, report: &mut Report) {
    match report.parsed(repo.text(DISPATCH_RS)) {
        Err(error) => report.add(DISPATCH_RS, 1, format!("構文として読めない: {error}")),
        Ok(file) => {
            let mut assigns = Assigns { found: Vec::new() };
            assigns.visit_file(&file);
            if assigns.found.is_empty() {
                report.add(DISPATCH_RS, 1, "最適化の段の命令の数 (self.stats.optimized_steps) を数えていない");
            }
            for (line, from_engine) in assigns.found {
                if !from_engine {
                    report.add(DISPATCH_RS, line, "最適化の段の命令の数は、実行器が返した Called::optimized_steps だけから足す (呼び出しを始めたブロックの段で steps をまとめて足さない)");
                }
            }
        }
    }
    // (ファイル, その段の欄, 他の段の欄)。どの段の出口も自分の欄へ足し、他の段の欄へは足さない。
    for (path, own, other) in [(TIER_RS, "Optimized", "Baseline"), (EMIT_RS, "Baseline", "Optimized")] {
        match report.parsed(repo.text(path)) {
            Err(error) => report.add(path, 1, format!("構文として読めない: {error}")),
            Ok(file) => {
                let mut counters = Counters { found: Vec::new() };
                counters.visit_file(&file);
                if !counters.found.iter().any(|(_, name)| name == own) {
                    report.add(path, 1, format!("この段の出口が自分の段の欄 (Counter::{own}) へ足していない"));
                }
                for (line, name) in &counters.found {
                    if name != own {
                        report.add(path, *line, format!("この段の出口が Counter::{name} へ足している (自分の段の欄 Counter::{own} だけへ足す。{other} へも足すと二重に数える)"));
                    }
                }
            }
        }
    }
}

/// 壊し方: 呼び出しを始めたブロックの段で、呼び出し全体の命令を最適化の段に数える。
pub(crate) fn by_first_block(repo: &mut Repo) {
    repo.edit(DISPATCH_RS, |text| {
        text.replace(
            &["self.stats.optimized_steps = self.stats.optimized_steps.saturating_add(called.optimized", "_steps);"].concat(),
            "if stage == Stage::Optimized {\n                self.stats.optimized_steps = self.stats.optimized_steps.saturating_add(called.steps);\n            }",
        )
    });
}

/// 壊し方: `+=` で、呼び出しの命令を全て最適化の段に数える。
pub(crate) fn add_assign_steps(repo: &mut Repo) {
    repo.edit(DISPATCH_RS, |text| {
        text.replace(
            &["self.stats.optimized_steps = self.stats.optimized_steps.saturating_add(called.optimized", "_steps);"].concat(),
            "self.stats.optimized_steps += called.steps;",
        )
    });
}

/// 壊し方: 最適化の段の出口が、最適化の段の欄へ足さない。
pub(crate) fn optimized_exit_uncounted(repo: &mut Repo) {
    repo.edit(TIER_RS, |text| text.replace(&["crate::emit::add_steps(&mut self.code, crate::emit::Counter::Optim", "ized, &used);"].concat(), ""));
}

/// 壊し方: 最適化の段の出口が、基本の段の欄へも足す (二重に数える)。
pub(crate) fn optimized_exit_counted_twice(repo: &mut Repo) {
    repo.edit(TIER_RS, |text| {
        text.replace(
            &["crate::emit::add_steps(&mut self.code, crate::emit::Counter::Optim", "ized, &used);"].concat(),
            "crate::emit::add_steps(&mut self.code, crate::emit::Counter::Baseline, &used);\n        crate::emit::add_steps(&mut self.code, crate::emit::Counter::Optimized, &used);",
        )
    });
}

/// 壊し方: 基本の段の出口が、最適化の段の欄へ足す。
pub(crate) fn baseline_exit_in_optimized(repo: &mut Repo) {
    repo.edit(EMIT_RS, |text| text.replace("    add_steps(&mut body, Counter::Baseline, &used);", "    add_steps(&mut body, Counter::Optimized, &used);"))
}
