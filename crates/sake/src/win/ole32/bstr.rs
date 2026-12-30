//! 実行の文脈から BSTR を書く。置き方は [`sake_winapi::bstr`]。

use sake_geom::Span;
use sake_winapi::bstr::write;
use sake_winapi::guest::Guest;

use crate::end::End;
use crate::win::ctx::{Ctx, DllState};
use crate::win::step::unfaulted;

pub use sake_winapi::bstr::{EXTRA, block_of, byte_room};

/// ヒープのブロック `block` (先頭と、中身の長さ) を BSTR にする ([`write`])。
///
/// # 契約
/// - 前: `block` は長さ + 6 バイト以上の使っているブロックの先頭 @caller
/// - 拒む: 書けなければ `None`、他の失敗なら `End`
/// - 後: BSTR の番地 @test(sake::guests bstr::the_default_host_matches_windows)
#[flux_rs::spec(fn<D>(&mut Ctx<D>, &str, Span<u32>, Option<Vec<u8>>) -> Result<Option<u32>, End>)]
pub fn fill<D: DllState>(ctx: &mut Ctx<'_, '_, D>, api: &'static str, block: Span<u32>, contents: Option<Vec<u8>>) -> Result<Option<u32>, End> {
    let process = ctx.process();
    match write(&mut Guest::new(ctx.env(), process), block, contents.as_deref()) {
        Ok(string) => Ok(Some(string)),
        Err(halt) => unfaulted(api, halt).map(|_| None),
    }
}
