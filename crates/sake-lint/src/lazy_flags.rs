//! 状態の記憶の EFLAGS の欄を書くのは、遅延したフラグの欄と一緒に書く所だけ。
//!
//! 最適化の段のブロックは EFLAGS を作らずに演算と引数 (`LAZY_OP`・`LAZY_A`・`LAZY_B`) を置く。読む所
//! (`abi::decode`・baseline の入口・最適化の段の入口) は `LAZY_OP` が 0 でなければ EFLAGS の欄を「前の
//! EFLAGS」として演算を当て直す。EFLAGS の欄に値を書いて `LAZY_OP` を 0 にしなければ、書いた値の上に古い
//! 演算が当たり、別の EFLAGS になる。
//!
//! そこで sake-wasm の中で EFLAGS の欄 (`abi::FLAGS`、abi.rs の中では `FLAGS`) を名指す関数を下の表に
//! 限り、書く関数はどれも `LAZY_OP` も名指す (または `materialize` を呼んで遅延を消してある) ことを確かめる。
//! 値そのものが正しいことは差分試験 (`sake-wasm` の tier・lazy) が確かめる。

use quote::ToTokens;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// EFLAGS の欄を名指してよい関数 (ファイル, 関数, 欄へ書くか)。
const OWNERS: [(&str, &str, bool); 10] = [
    ("crates/sake-wasm/src/abi.rs", "encode", true),
    ("crates/sake-wasm/src/abi.rs", "decode", false),
    ("crates/sake-wasm/src/tier.rs", "input_offset", false),
    ("crates/sake-wasm/src/tier/lazy.rs", "store_flags", true),
    ("crates/sake-wasm/src/tier/lazy.rs", "store_loop_flags", true),
    ("crates/sake-wasm/src/tier/region.rs", "store_carried_flags", true),
    ("crates/sake-wasm/src/chain.rs", "materialize", true),
    ("crates/sake-wasm/src/chain.rs", "warm_body", true),
    ("crates/sake-wasm/src/emit.rs", "module", true),
    ("crates/sake-wasm/src/abi.rs", "flags", false),
];

/// 関数ごとに EFLAGS の欄を名指す所を集める。
struct Slots<'a> {
    path: &'a str,
    /// 今いる関数の名前。
    within: String,
    report: &'a mut Report,
}

impl Slots<'_> {
    fn enter(&mut self, sig: &syn::Signature, block: &syn::Block) {
        let outer = std::mem::replace(&mut self.within, sig.ident.to_string());
        let owner = OWNERS.iter().find(|(path, name, _)| *path == self.path && sig.ident == name);
        if let Some((_, name, writes)) = owner
            && *writes
        {
            let body = block.to_token_stream().to_string();
            if !(body.contains("LAZY_OP") || body.contains("materialize (")) {
                let line = syn::spanned::Spanned::span(&sig.ident).start().line;
                self.report.add(self.path, line, format!("{name} が EFLAGS の欄を書くのに LAZY_OP を書いていない (古い遅延したフラグが書いた値の上に当たる)"));
            }
        }
        self.visit_block(block);
        self.within = outer;
    }
}

impl<'ast> Visit<'ast> for Slots<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.enter(&node.sig, &node.block);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.enter(&node.sig, &node.block);
    }

    fn visit_path(&mut self, node: &'ast syn::Path) {
        let names: Vec<String> = node.segments.iter().map(|segment| segment.ident.to_string()).collect();
        let flags = match names.as_slice() {
            [.., module, last] => module == "abi" && last == "FLAGS",
            [last] => last == "FLAGS" && self.path == "crates/sake-wasm/src/abi.rs",
            [] => false,
        };
        if flags && !OWNERS.iter().any(|(path, name, _)| *path == self.path && *name == self.within) {
            let line = syn::spanned::Spanned::span(node).start().line;
            let within = if self.within.is_empty() { "関数の外" } else { self.within.as_str() };
            self.report.add(self.path, line, format!("{within} が状態の記憶の EFLAGS の欄を名指している (EFLAGS の欄は遅延したフラグの欄と一緒に書く関数だけが扱う。tier.rs なら store_flags を使う)"));
        }
        syn::visit::visit_path(self, node);
    }
}

/// sake-wasm で EFLAGS の欄を扱うのは表の関数だけで、書く関数は遅延したフラグの欄も書く。
pub fn flags_slot_owners(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake-wasm/src/", ".rs") {
        match report.parsed(text) {
            Ok(file) => Slots { path, within: String::new(), report }.visit_file(&file),
            Err(error) => report.add(path, error.span().start().line, format!("構文木に読めない: {error}")),
        }
    }
}

/// 自己試験: 抜けるときにレジスタと一緒に EFLAGS の欄を直に書く (遅延したフラグの欄を残す)。
pub(crate) fn flags_stored_beside_registers(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/tier/store.rs", |text| text.replacen("        self.store_flags(&step);", "        self.store_word(abi::FLAGS, step.after.flags);", 1));
}

/// 自己試験: baseline の入口で作った EFLAGS を書くのに LAZY_OP を 0 にしない (読むのも隣の欄の名で書く)。
pub(crate) fn materialize_keeps_lazy(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/chain.rs", |text| {
        text.replacen("    body.push(Instruction::I32Const(0));\n    body.push(Instruction::I32Const(0));\n    body.push(Instruction::I32Store(crate::emit::at(abi::LAZY_OP, 2)));\n    body.push(Instruction::End);\n}", "    body.push(Instruction::End);\n}", 1)
            .replace("crate::emit::at(abi::LAZY_OP, 2)", "crate::emit::at(abi::LAZY_A.saturating_sub(4), 2)")
    });
}

/// 自己試験: 状態を作るときに遅延したフラグの欄を書かない。
pub(crate) fn encode_without_lazy(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/abi.rs", |text| text.replacen("    put(LAZY_OP, 0);\n", "", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "flags-slot-owners",
    kind: crate::Kind::Structure,
    about: "sake-wasm で状態の記憶の EFLAGS の欄を扱うのは決めた関数だけで、書く関数は遅延したフラグの欄 (LAZY_OP) も書く (古い遅延したフラグが書いた EFLAGS の上に当たらない)",
    check: flags_slot_owners,
    breaks: &[flags_stored_beside_registers, materialize_keeps_lazy, encode_without_lazy],
};
