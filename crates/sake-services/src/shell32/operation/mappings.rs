//! 答えの欄と、FOF_WANTMAPPINGHANDLE の名前の対応表 (`SHFreeNameMappings` で解放する)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::handles::Handle;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_kernel32::shellfile;
use sake_shell32_core::fileop::layout::{Renamed, mapping_block, mapping_size};
use sake_winapi::word::Word;

use super::run::Run;
use crate::shell32::cases::Shell32Case;
use crate::shell32::Shell32;

impl Run {
    /// 避けた名前の対応表をゲストのヒープに作り、その番地を返す。求められていないか避けていなければ 0。
    pub(super) fn mappings(&self, ctx: &mut Ctx<'_, '_, Shell32>, word: Word) -> Result<u32, End> {
        if !self.flags.want_mappings() || self.renamed.is_empty() {
            return Ok(0);
        }
        let renamed: Vec<Renamed> = self.renamed.iter().map(|(old, new)| Renamed { old: shellfile::full_name(old), new: shellfile::full_name(new) }).collect();
        let api = self.api;
        let block = ctx.heap_alloc(mapping_size(word, &renamed))?.ok_or(unsupported(api, Shell32Case::HeapExhausted))?;
        if abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), &mapping_block(word, block, &renamed)).or_fault()?.is_err() {
            return Err(unsupported(api, Shell32Case::HeapExhausted));
        }
        Ok(block)
    }
}

/// fAnyOperationsAborted に 0 を、hNameMappings に `table` を書く。
pub(super) fn answer(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, [aborted, mappings]: [Va; 2], word: Word, table: u32) -> Result<(), End> {
    let aborted_bytes: &[u8] = &[0; 4];
    let mut pointer = table.to_le_bytes().to_vec();
    if word == Word::Wide {
        pointer.extend([0; 4]);
    }
    for (at, bytes) in [(aborted, aborted_bytes), (mappings, pointer.as_slice())] {
        if abi::write_bytes(ctx.process(), ctx.env(), at, bytes).or_fault()?.is_err() {
            return Err(unsupported(api, Shell32Case::UnwritableFileOperation));
        }
    }
    Ok(())
}

/// `SHFreeNameMappings(対応表)`。
///
/// # 契約
/// - 拒む: NULL でもブロックでもない番地 (Windows で測っていない) は `End`
/// - 後: NULL なら何もしない。他はブロックを解放する @test(sake::guests shfileop2::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Handle,)) -> Result<Reply, End>)]
pub(super) fn sh_free_name_mappings(ctx: &mut Ctx<'_, '_, Shell32>, (table,): (Handle,)) -> Result<Reply, End> {
    if table.0 != 0 && !ctx.heap_free(table.0) {
        return Err(unsupported("SHFreeNameMappings", Shell32Case::ForeignNameMappings));
    }
    Ok(Reply::Return(0))
}
