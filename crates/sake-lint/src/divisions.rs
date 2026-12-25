//! Wasm の割り算は止まらない形の除数でだけ割る (DIV/IDIV の持ち上げ)。
//!
//! Wasm の整数の割り算は、0 で割ると止まり (trap)、i64.div_s / i32.div_s は最小値を -1 で割っても止まる。
//! 最適化の段は本筋の値を時の順に計算するので、64 ビットの割り算の値 (`Node::Wide`) は #DE の作用
//! (`Effect::Trap`) より先に計算されることがあり、#DE になる入力でも Wasm が止まってはいけない (止まると
//! 実行器ごと落ち、命令の前の状態で #DE として抜けられない)。そこで Wasm の割り算の命令は
//! crates/sake-wasm/src/divide.rs の `divide` の中でだけ積み (最適化の段と 64 ビットのブロックが共に使う)、`divide` は除数を `select` で止まらない値に
//! 替えた直後に割る (`stack.op(Instruction::Select);` の次の文が `stack.op(instruction);`)。
//!
//! 入力ごとの意味は試験 `divisions_in_optimized_blocks_match_the_reference` が参照実行器と比べる。

use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 割り算を積む唯一の所。
const TIER: &str = "crates/sake-wasm/src/divide.rs";
/// 割り算を積む関数。
const GUARD: &str = "divide";
/// Wasm の整数の割り算の命令。
const DIVISIONS: [&str; 8] = ["I32DivS", "I32DivU", "I32RemS", "I32RemU", "I64DivS", "I64DivU", "I64RemS", "I64RemU"];

/// 関数ごとに、Wasm の割り算の命令を名指す所を集める。
struct Uses {
    /// 今いる関数の名前。
    function: String,
    /// (関数の名前, 行)。
    found: Vec<(String, usize)>,
}

impl<'ast> Visit<'ast> for Uses {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        let outer = core::mem::replace(&mut self.function, node.sig.ident.to_string());
        syn::visit::visit_item_fn(self, node);
        self.function = outer;
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        let outer = core::mem::replace(&mut self.function, node.sig.ident.to_string());
        syn::visit::visit_impl_item_fn(self, node);
        self.function = outer;
    }

    fn visit_path(&mut self, node: &'ast syn::Path) {
        if let Some(last) = node.segments.last()
            && DIVISIONS.iter().any(|name| last.ident == name)
            && node.segments.len() >= 2
        {
            self.found.push((self.function.clone(), last.ident.span().start().line));
        }
        syn::visit::visit_path(self, node);
    }
}

/// divide.rs の `divide` の文 (無ければ None)。
fn guard_body(file: &syn::File) -> Option<Vec<String>> {
    for item in &file.items {
        if let syn::Item::Fn(function) = item
            && function.sig.ident == GUARD
        {
            return Some(function.block.stmts.iter().map(|stmt| stmt.to_token_stream().to_string()).collect());
        }
        let syn::Item::Impl(block) = item else { continue };
        for inner in &block.items {
            if let syn::ImplItem::Fn(function) = inner
                && function.sig.ident == GUARD
            {
                return Some(function.block.stmts.iter().map(|stmt| stmt.to_token_stream().to_string()).collect());
            }
        }
    }
    None
}

/// Wasm の割り算は tier.rs の `divide` でだけ、除数を select で替えた直後に積む。
pub fn wasm_divisions_guarded(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake-wasm/src/", ".rs") {
        let Ok(file) = syn::parse_file(text) else {
            report.add(path, 1, "Rust として読めない");
            continue;
        };
        let mut uses = Uses { function: String::new(), found: Vec::new() };
        uses.visit_file(&file);
        for (function, line) in uses.found {
            if path != TIER || function != GUARD {
                report.add(path, line, format!("Wasm の割り算の命令を {function} で積んでいる (除数を止まらない値に替える divide.rs の {GUARD} を通す。#DE の入力で Wasm が止まる)"));
            }
        }
        if path == TIER {
            match guard_body(&file) {
                None => report.add(TIER, 1, format!("割り算を積む {GUARD} が無い")),
                Some(stmts) => {
                    let n = stmts.len();
                    let tail = stmts.get(n.saturating_sub(2)..).unwrap_or(&[]);
                    if tail != ["stack . op (Instruction :: Select) ;", "stack . op (instruction) ;"] {
                        report.add(TIER, file.span().start().line, format!("{GUARD} が、除数を select で止まらない値に替えた直後に割っていない (最後の二文が `stack.op(Instruction::Select);` と `stack.op(instruction);` でない)"));
                    }
                }
            }
        }
    }
}

/// 自己試験: 符号つきの商を、除数を替えずに直に割る。
pub(crate) fn unguarded_division(repo: &mut Repo) {
    repo.edit(TIER, |text| text.replacen("    divide(stack, Division::QuotientS, from, divisor);\n", "    dividend(stack, from);\n    stack.value(divisor);\n    stack.op(Instruction::I64ExtendI32S);\n    stack.op(Instruction::I64DivS);\n", 1));
}

/// 自己試験: `divide` が除数を替えずに割る。
pub(crate) fn guard_without_select(repo: &mut Repo) {
    repo.edit(TIER, |text| text.replacen("    stack.op(Instruction::Select);\n    stack.op(instruction);\n", "    stack.op(Instruction::Drop);\n    stack.op(instruction);\n", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "wasm-divisions-guarded",
    kind: crate::Kind::Structure,
    about: "Wasm の整数の割り算の命令は divide.rs の divide でだけ、除数を select で止まらない値に替えた直後に積む (#DE の入力で Wasm が止まらない)",
    check: wasm_divisions_guarded,
    breaks: &[unguarded_division, guard_without_select],
};
