//! 共通のメモリの契約に Wasm の実行器だけの機能を混ぜない (レビュー c874c9f §3.4)。
//!
//! 領域 (`Region`) はバイトの置き場 (伸ばす・読む・書く・0 にする) だけで、翻訳したブロックの記憶の中の
//! 番地 (`base`) は `BlockRegion` が持つ。参照実行器の領域は `BlockRegion` でなく (region.rs の
//! compile_fail の試験)、速い経路の領域の先頭は、実行器が `Executor::blocks` で渡したものだけを使う
//! (`Memory::fast` は領域に番地を尋ねない)。

use syn::spanned::Spanned;

use crate::{Repo, Report};

/// 規則の説明。
pub(crate) const ABOUT: &str = "領域 (Region) はバイトの置き場だけで、ブロックの記憶の中の番地は BlockRegion が持つ。参照実行器の領域は BlockRegion でない";
/// 領域の契約。
const REGION_RS: &str = "crates/sake-wasm/src/region.rs";
/// 実行器。
const EXECUTOR_RS: &str = "crates/sake/src/run/executor.rs";
/// メモリへのアクセス。
const MEM_RS: &str = "crates/sake/src/mem.rs";
/// 参照実行器の領域が BlockRegion でないことを確かめる試験。
const NOT_BLOCKS: &str = "//! ```compile_fail\n//! // 参照実行器の領域は、ブロックの記憶の中の番地を持たない。\n//! fn blocks<R: sake_wasm::region::BlockRegion>() {}\n//! blocks::<sake_wasm::region::VecRegion>();\n//! ```";

/// 領域の契約を確かめる。
pub fn neutral_region(repo: &Repo, report: &mut Report) {
    if let Ok(file) = report.parsed(repo.text(REGION_RS)) {
        for item in &file.items {
            if let syn::Item::Trait(item) = item
                && item.ident == "Region"
            {
                for inner in &item.items {
                    if let syn::TraitItem::Fn(func) = inner
                        && func.sig.ident == "base"
                    {
                        report.add(REGION_RS, func.span().start().line, "Region に Wasm の実行器だけの base を足さない (BlockRegion に置く)");
                    }
                }
            }
            if let syn::Item::Impl(item) = item
                && item.trait_.as_ref().is_some_and(|(_, path, _)| path.segments.last().is_some_and(|last| last.ident == "BlockRegion"))
                && quote::ToTokens::to_token_stream(&*item.self_ty).to_string() == "VecRegion"
            {
                report.add(REGION_RS, item.span().start().line, "参照実行器の領域 (VecRegion) を BlockRegion にしない");
            }
        }
    }
    if !repo.text(REGION_RS).replace("\r\n", "\n").contains(NOT_BLOCKS) {
        report.add(REGION_RS, 1, "参照実行器の領域が BlockRegion でないことを確かめる compile_fail の試験が無い");
    }
    if !repo.text(EXECUTOR_RS).replace("\r\n", "\n").contains("    fn blocks(_: &VecRegion) -> Option<u32> {\n        None\n    }") {
        report.add(EXECUTOR_RS, 1, "参照実行器が領域にブロックの記憶の中の番地を求めている (blocks は None)");
    }
    let fast = crate::syntax::functions(MEM_RS, repo.text(MEM_RS), "fast", report);
    if fast.iter().any(|fast| fast.calls.contains("base")) {
        report.add(MEM_RS, 1, "速い経路が領域に番地を尋ねている (実行器が Executor::blocks で渡したものを使う)");
    }
}

/// 自己試験: Region に base を戻す。
pub(crate) fn base_in_region(repo: &mut Repo) {
    repo.edit(REGION_RS, |text| text.replacen("    fn zero(&mut self, at: u64, len: u64) -> bool;\n}", "    fn zero(&mut self, at: u64, len: u64) -> bool;\n    fn base(&self) -> u32;\n}", 1));
}

/// 自己試験: 参照実行器の領域を BlockRegion にする。
pub(crate) fn plain_is_blocks(repo: &mut Repo) {
    repo.append(REGION_RS, "impl BlockRegion for VecRegion {\n    fn base(&self) -> u32 { 0 }\n}\n");
}

/// 自己試験: 速い経路が領域に番地を尋ねる。
pub(crate) fn fast_asks_region(repo: &mut Repo) {
    repo.edit(MEM_RS, |text| text.replacen("        let region = self.blocks?;", "        let region = self.blocks.map(|_| self.region.base())?;", 1));
    repo.append(MEM_RS, "trait RegionBase {\n    fn base(&self) -> u32 { 0 }\n}\nimpl<T: Region + ?Sized> RegionBase for T {}\n");
}

/// 自己試験: 参照実行器が番地を渡す。
pub(crate) fn reference_gives_blocks(repo: &mut Repo) {
    repo.edit(EXECUTOR_RS, |text| text.replacen("    fn blocks(_: &VecRegion) -> Option<u32> {\n        None\n    }", "    fn blocks(_: &VecRegion) -> Option<u32> {\n        Some(0)\n    }", 1));
}
