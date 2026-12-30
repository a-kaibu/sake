//! msvfw32 の DrawDib: 開く (`DrawDibOpen`)、DIB を DC へ写す (`DrawDibDraw`)、閉じる (`DrawDibClose`)。
//!
//! Windows 実機 (guest/drawdib.golden): 元の矩形は画像の左上から測り、gdi32 の StretchDIBits と同じ写像で SRCCOPY する。
//! DC の伸縮のモードは COLORONCOLOR のまま残る (DDF_SAME_HDC なら前のまま)。上から下への並びの DIB は写さずに FALSE。最後のエラーは変えない。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::Va;
use sake::win::args::{Coord, DrawDib, Extent, Flags, Hdc, Number, RasterOp};
use sake::win::{Reply, state};
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::msvfw32::cases::Msvfw32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use sake_geom::Size;
use sake_media_core::drawdib::{Place, placed};

use super::Msvfw32;

/// DrawDib の関数。
pub static APIS: [Api; 3] = [
    api!(Msvfw32, "DrawDibOpen", portable draw_dib_open, loads Unmeasured),
    api!(Msvfw32, "DrawDibDraw", portable draw_dib_draw),
    api!(Msvfw32, "DrawDibClose", portable draw_dib_close),
];

#[cfg(kani)]
mod proofs;

/// SRCCOPY・DIB_RGB_COLORS・COLORONCOLOR。
const SRCCOPY: u32 = 0x00CC_0020;
const DIB_RGB_COLORS: u32 = 0;
const COLORONCOLOR: u32 = 3;
/// DDF_SAME_HDC: DC は前の DrawDibDraw のまま (伸縮のモードを決め直さない)。
const DDF_SAME_HDC: u32 = 0x4;
/// BITMAPINFOHEADER の大きさ。
const HEADER: u32 = 40;
/// 最初の HDRAWDIB と、次との間 (ヒープの番地と同じく 8 の倍数)。
const FIRST: u32 = 0x00DD_0000;
const STEP: u32 = 0x10;

/// 旗 `flags` で写すか。
///
/// # 契約
/// - 拒む: DDF_SAME_HDC (4)・DDF_SAME_DRAW (8)・DDF_DONTDRAW (0x10)・DDF_JUSTDRAWIT (0x80)・DDF_NOTKEYFRAME (0x800) の一つでも 0 でもなければ `None` (測っていない)
/// - 後: DDF_DONTDRAW と DDF_NOTKEYFRAME は偽、他は真 @kani(msvfw32_draw_flags) @test(sake::guests drawdib::the_default_host_matches_windows)
pub(super) const fn draws(flags: u32) -> Option<bool> {
    match flags {
        0 | 0x4 | 0x8 | 0x80 => Some(true),
        0x10 | 0x800 => Some(false),
        _ => None,
    }
}

/// 最後に作った番号 `made` (0 はまだ無い) の次の HDRAWDIB。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 最初は [`FIRST`]、後は前より [`STEP`] 大きい、0 でない値 @kani(msvfw32_next_handle)
pub(super) const fn next_handle(made: u32) -> Option<u32> {
    if made == 0 { Some(FIRST) } else { made.checked_add(STEP) }
}

/// HDRAWDIB `handle` を閉じる答え。`open` は開いているか。
///
/// # 契約
/// - 拒む: NULL でも開いているものでもなければ `None`
/// - 後: NULL なら FALSE、開いていれば TRUE @kani(msvfw32_closing) @test(sake::guests drawdib::the_default_host_matches_windows)
pub(super) const fn closing(handle: u32, open: bool) -> Option<u32> {
    match (handle, open) {
        (0, _) => Some(FALSE),
        (_, true) => Some(TRUE),
        (_, false) => None,
    }
}

/// # 契約
/// - 拒む: スレッド環境へ最後のエラーを書けないか、番号が尽きれば `End`
/// - 後: 0 でない新しい HDRAWDIB。プロセスの最初の一度は表示の設定を探して最後のエラーを ERROR_FILE_NOT_FOUND にし、後は変えない @test(sake::guests drawdib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msvfw32>, ()) -> Result<Reply, End>)]
fn draw_dib_open(ctx: &mut Ctx<'_, '_, Msvfw32>, (): ()) -> Result<Reply, End> {
    let made = ctx.dll().made;
    let handle = next_handle(made).ok_or(state("HDRAWDIB の番号"))?;
    if made == 0 {
        ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
    }
    let state = ctx.dll_mut();
    state.made = handle;
    state.open.insert(handle);
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 拒む: NULL でも開いているものでもない HDRAWDIB なら `End`
/// - 後: 閉じて TRUE。NULL なら FALSE。どちらも最後のエラーは変えない @test(sake::guests drawdib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msvfw32>, (DrawDib,)) -> Result<Reply, End>)]
fn draw_dib_close(ctx: &mut Ctx<'_, '_, Msvfw32>, (handle,): (DrawDib,)) -> Result<Reply, End> {
    let answer = closing(handle.0, ctx.dll().open.contains(&handle.0)).ok_or(unsupported("DrawDibClose", Msvfw32Case::UnknownDrawDib))?;
    ctx.dll_mut().open.remove(&handle.0);
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: NULL でも開いているものでもない HDRAWDIB、読めない見出し、[`draws`] と [`placed`] の拒むもの、gdi32 の StretchDIBits の拒むものなら `End`
/// - 後: DC の伸縮のモードを COLORONCOLOR にし (DDF_SAME_HDC なら変えない)、元の矩形 (画像の左上から) を写して TRUE。NULL の画素は見出しの続き。HDRAWDIB・DC・見出しが NULL か、上から下への並びなら FALSE。最後のエラーは変えない @test(sake::guests drawdib::the_default_host_matches_windows)
/// - 順序: 伸縮のモードを変えてから写す
#[flux_rs::spec(fn(&mut Ctx<Msvfw32>, (DrawDib, Hdc, Coord, Coord, Extent, Extent, Va, Va, Coord, Coord, Extent, Extent, Flags)) -> Result<Reply, End>)]
fn draw_dib_draw(ctx: &mut Ctx<'_, '_, Msvfw32>, (handle, dc, x, y, width, height, header, bits, xs, ys, swidth, sheight, flags): (DrawDib, Hdc, Coord, Coord, Extent, Extent, Va, Va, Coord, Coord, Extent, Extent, Flags)) -> Result<Reply, End> {
    const API: &str = "DrawDibDraw";
    if handle.0 == 0 || dc.0 == 0 || header.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if !ctx.dll().open.contains(&handle.0) {
        return Err(unsupported(API, Msvfw32Case::UnknownDrawDib));
    }
    let mut head = [0u8; 12];
    abi::read_into(ctx.process(), ctx.env(), header, &mut head).or_unsupported(API, Msvfw32Case::UnreadableHeader)?;
    let word = |at: usize| head.get(at..at.saturating_add(4)).and_then(|word| word.try_into().ok()).map(i32::from_le_bytes).absent(Absent::PastEnd, 0);
    let image = Size { width: word(4), height: word(8) };
    if word(0) != HEADER.cast_signed() || image.width < 0 {
        return Err(unsupported(API, Msvfw32Case::OtherDrawForm));
    }
    let draws = draws(flags.0).ok_or(unsupported(API, Msvfw32Case::OtherDrawFlags))?;
    let asked = Place { to: (x.0, y.0), size: (width.0, height.0), from: (xs.0, ys.0), source: (swidth.0, sheight.0) };
    let place = placed(asked, image).ok_or(unsupported(API, Msvfw32Case::OtherDrawForm))?;
    if flags.0 & DDF_SAME_HDC == 0 {
        super::needs::set_stretch_mode(ctx, dc, Number(COLORONCOLOR))?;
    }
    if image.height < 0 {
        return Ok(Reply::Return(FALSE));
    }
    if !draws || place.size.0 == 0 || place.size.1 == 0 || place.source.0 == 0 || place.source.1 == 0 {
        return Ok(Reply::Return(TRUE));
    }
    let bits = if bits.get() == 0 { header.wrapping_add(HEADER) } else { bits };
    let args = (dc, Coord(place.to.0), Coord(place.to.1), Extent(place.size.0), Extent(place.size.1), Coord(place.from.0), Coord(place.below(image)), Extent(place.source.0), Extent(place.source.1), bits, header, Number(DIB_RGB_COLORS), RasterOp(SRCCOPY));
    super::needs::stretch(ctx, args)?;
    Ok(Reply::Return(TRUE))
}
