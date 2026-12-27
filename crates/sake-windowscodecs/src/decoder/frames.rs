//! デコーダーの絵の数と絵。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::args::{ComObject, Index};
use sake::win::ctx::Ctx;
use sake::win::state;

use super::decoding;
use crate::Windowscodecs;
use crate::objects::{Face, given, retain, settled, write};
use sake_windowscodecs_core::refusal::Refusal;

/// IWICBitmapDecoder::GetFrameCount。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は絵の数を書いて S_OK。GIF は終わりまで流れを読み進める @test(sake::guests wicdecoder::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_frame_count(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapDecoder::GetFrameCount";
    if decoding(ctx, API, this.0)?.animation.is_some() {
        return crate::incoming::gif::counted(ctx, this.0, out);
    }
    let count = u32::try_from(decoding(ctx, API, this.0)?.file.pictures.len()).map_err(|_| state("絵の数"))?;
    settled(given(out).and_then(|()| {
        crate::frame::scanned(ctx, API, this.0, usize::MAX, true)?;
        write(ctx, out, &count.to_le_bytes())
    }))
}

/// IWICBitmapDecoder::GetFrame。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、無い番目は FRAMEMISSING (出力先は触らない)。他は番目ごとに決まった一つのポインタを書き、参照を一つ増やして S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 絵の区画を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_frame(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, number, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapDecoder::GetFrame";
    if decoding(ctx, API, this.0)?.animation.is_some() {
        return crate::incoming::gif::chosen(ctx, this.0, number.0, out);
    }
    let known = crate::frame::picture(decoding(ctx, API, this.0)?, number.0).is_some();
    settled(given(out).and_then(|()| {
        crate::frame::scanned(ctx, API, this.0, host_len(number.0).saturating_add(1), false)?;
        if !known {
            return Err(Refusal::FrameMissing.into());
        }
        let addr = crate::objects::shown(ctx, this.0, Face::Frame(number.0))?;
        write(ctx, out, &addr.to_le_bytes())?;
        retain(ctx, API, addr)?;
        Ok(())
    }))
}
