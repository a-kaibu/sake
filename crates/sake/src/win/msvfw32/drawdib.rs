//! msvfw32 の DrawDib: 開く (`DrawDibOpen`)、DIB を DC へ写す (`DrawDibDraw`)、閉じる (`DrawDibClose`)。
//!
//! Windows 実機 (guest/drawdib.golden): 元の矩形は画像の左上から測り、gdi32 の StretchDIBits と同じ写像で SRCCOPY する。
//! DC の伸縮のモードは COLORONCOLOR のまま残る (DDF_SAME_HDC なら前のまま)。上から下への並びの DIB は写さずに FALSE。最後のエラーは変えない。

use crate::end::End;
use crate::guest::Va;
use crate::win::args::{Coord, DrawDib, Extent, Flags, Hdc, Number, RasterOp};
use crate::win::{Reply, state};
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Msvfw32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::Msvfw32;

/// DrawDib の関数。
pub static APIS: [Api; 3] = [
    api!(Msvfw32, "DrawDibOpen", typed draw_dib_open, loads Unmeasured),
    api!(Msvfw32, "DrawDibDraw", typed draw_dib_draw),
    api!(Msvfw32, "DrawDibClose", typed draw_dib_close),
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

/// 写す矩形: 写し先の左上と大きさ、元の左上 (画像の左上から) と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place {
    /// 写し先の左上。
    pub to: (i32, i32),
    /// 写し先の大きさ。
    pub size: (i32, i32),
    /// 元の左上。
    pub from: (i32, i32),
    /// 元の大きさ。
    pub source: (i32, i32),
}

/// -1 の大きさ `asked` の代わりの `own`。
///
/// # 契約
/// - 後: `asked` が -1 なら `own`、他は `asked` @kani(msvfw32_own_size)
///
/// 篩型で絞らない: 大きさはどの値でも (選ぶだけ)
pub(super) const fn or_own(asked: i32, own: i32) -> i32 {
    if asked == -1 { own } else { asked }
}

/// 一つの向きの、画像の大きさ `whole` に収めた写し先の始め・元の始め・長さ。`to`・`from` は始め、`len` は両方の長さ。
///
/// # 契約
/// - 拒む: 元の始めが負か、和が 32 ビットに収まらなければ `None`
/// - 後: 元の `[from, from+len)` のうち画像の中の部分。画像の外なら長さ 0 @kani(msvfw32_clipped)
///
/// 篩型で絞らない: 座標はどの値でも (比べて引くだけ)
pub(super) const fn clipped(from: i32, len: i32, whole: i32) -> Option<i32> {
    if from < 0 {
        return None;
    }
    let Some(rest) = whole.checked_sub(from) else { return None };
    let rest = if rest < 0 { 0 } else { rest };
    Some(if len < rest { len } else { rest })
}

/// 画像 `image` (幅と高さ) から写す矩形 `asked` を、-1 の大きさを決めて画像に収めたもの。
///
/// # 契約
/// - 拒む: 元の始めが負、-1 の元の大きさで始めが 0 でない、-1 より小さい大きさ、画像の外に出る伸縮なら `None` (測っていない)
/// - 後: -1 の写し先は元と同じ大きさ、-1 の元は画像の大きさ。画像の外に出る等倍は画像の中の部分 @test(sake::guests drawdib::the_default_host_matches_windows) @test(the_source_is_clipped_to_the_image)
///
/// 篩型で絞らない: 座標はどの値でも (比べて引くだけ)
pub(super) fn placed(asked: Place, image: (i32, i32)) -> Option<Place> {
    if (asked.source.0 == -1 && asked.from.0 != 0) || (asked.source.1 == -1 && asked.from.1 != 0) {
        return None;
    }
    let source = (or_own(asked.source.0, image.0), or_own(asked.source.1, image.1));
    let size = (or_own(asked.size.0, source.0), or_own(asked.size.1, source.1));
    if source.0 < 0 || source.1 < 0 || size.0 < 0 || size.1 < 0 {
        return None;
    }
    let inside = (clipped(asked.from.0, source.0, image.0)?, clipped(asked.from.1, source.1, image.1)?);
    if inside == source {
        return Some(Place { size, source, ..asked });
    }
    (size == source).then_some(Place { size: inside, source: inside, ..asked })
}

/// 旗 `flags` で写すか。
///
/// # 契約
/// - 拒む: DDF_SAME_HDC (4)・DDF_SAME_DRAW (8)・DDF_DONTDRAW (0x10)・DDF_JUSTDRAWIT (0x80)・DDF_NOTKEYFRAME (0x800) の一つでも 0 でもなければ `None` (測っていない)
/// - 後: DDF_DONTDRAW と DDF_NOTKEYFRAME は偽、他は真 @kani(msvfw32_draw_flags) @test(sake::guests drawdib::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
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
///
/// 篩型で絞らない: 番号はどの値でも (足すだけ)
pub(super) const fn next_handle(made: u32) -> Option<u32> {
    if made == 0 { Some(FIRST) } else { made.checked_add(STEP) }
}

/// HDRAWDIB `handle` を閉じる答え。`open` は開いているか。
///
/// # 契約
/// - 拒む: NULL でも開いているものでもなければ `None`
/// - 後: NULL なら FALSE、開いていれば TRUE @kani(msvfw32_closing) @test(sake::guests drawdib::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 引数が無い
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msvfw32>, (DrawDib,)) -> Result<Reply, End>)]
fn draw_dib_close(ctx: &mut Ctx<'_, '_, Msvfw32>, (handle,): (DrawDib,)) -> Result<Reply, End> {
    let answer = closing(handle.0, ctx.dll().open.contains(&handle.0)).ok_or(unsupported("DrawDibClose", Msvfw32Case::UnknownDrawDib))?;
    ctx.dll_mut().open.remove(&handle.0);
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: NULL でも開いているものでもない HDRAWDIB、読めない見出し、[`draws`] と [`placed`] の拒むもの、gdi32 の StretchDIBits の拒むものなら `End`
/// - 後: DC の伸縮のモードを COLORONCOLOR にし (DDF_SAME_HDC なら変えない)、元の矩形 (画像の左上から) を写して TRUE。NULL の画素は見出しの続き。HDRAWDIB・DC・見出しが NULL か、上から下への並びなら FALSE。最後のエラーは変えない @test(sake::guests drawdib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 伸縮のモードを変えた後で写す途中で止まる
/// - 順序: 伸縮のモードを変えてから写す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
    abi::read_into(ctx.core().process, ctx.env(), header, &mut head).or_unsupported(API, Msvfw32Case::UnreadableHeader)?;
    let word = |at: usize| head.get(at..at.saturating_add(4)).and_then(|word| word.try_into().ok()).map_or(0, i32::from_le_bytes);
    let image = (word(4), word(8));
    let whole = (image.0, image.1.saturating_abs());
    if word(0) != HEADER.cast_signed() || image.0 < 0 {
        return Err(unsupported(API, Msvfw32Case::OtherDrawForm));
    }
    let draws = draws(flags.0).ok_or(unsupported(API, Msvfw32Case::OtherDrawFlags))?;
    let signed = |a: u32, b: u32| (a.cast_signed(), b.cast_signed());
    let asked = Place { to: signed(x.0, y.0), size: signed(width.0, height.0), from: signed(xs.0, ys.0), source: signed(swidth.0, sheight.0) };
    let place = placed(asked, whole).ok_or(unsupported(API, Msvfw32Case::OtherDrawForm))?;
    if flags.0 & DDF_SAME_HDC == 0 {
        super::needs::set_stretch_mode(ctx, dc, Number(COLORONCOLOR))?;
    }
    if image.1 < 0 {
        return Ok(Reply::Return(FALSE));
    }
    if !draws || place.size.0 == 0 || place.size.1 == 0 || place.source.0 == 0 || place.source.1 == 0 {
        return Ok(Reply::Return(TRUE));
    }
    let bits = if bits.get() == 0 { header.wrapping_add(HEADER) } else { bits };
    // StretchDIBits の元の y は画像の下から数える。
    let below = image.1.saturating_sub(place.from.1).saturating_sub(place.source.1);
    let at = |word: i32| Coord(word.cast_unsigned());
    let extent = |word: i32| Extent(word.cast_unsigned());
    let args = (dc, at(place.to.0), at(place.to.1), extent(place.size.0), extent(place.size.1), at(place.from.0), at(below), extent(place.source.0), extent(place.source.1), bits, header, Number(DIB_RGB_COLORS), RasterOp(SRCCOPY));
    super::needs::stretch(ctx, args)?;
    Ok(Reply::Return(TRUE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_source_is_clipped_to_the_image() {
        let place = |size, from, source| Place { to: (2, 3), size, from, source };
        let image = (8, 6);
        assert_eq!(placed(place((-1, -1), (0, 0), (-1, -1)), image), Some(place((8, 6), (0, 0), (8, 6))));
        assert_eq!(placed(place((8, 6), (4, 3), (8, 6)), image), Some(place((4, 3), (4, 3), (4, 3))));
        assert_eq!(placed(place((16, 12), (0, 0), (8, 6)), image), Some(place((16, 12), (0, 0), (8, 6))));
        for refused in [place((16, 12), (4, 3), (8, 6)), place((8, 6), (-1, 0), (8, 6)), place((8, 6), (1, 0), (-1, 6)), place((-2, 6), (0, 0), (8, 6))] {
            assert_eq!(placed(refused, image), None, "{refused:?}");
        }
    }
}
