//! 絵を作る関数と、捨てる関数。確保に失敗したときの他は、どの関数も最後のエラーを変えない (guest/gdipbmp.golden)。

use sake_geom::Size;
use sake_gdiplus_rules::brush::Image;
use sake_gdiplus_rules::loaded::REAL_DPI;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::{Given, Plane, given, packed_size};
use sake_gdiplus_rules::status::Status;
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{DataLength, Extent, GpGraphics, GpImage, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::State;
use crate::image::dib::{Dib, dib_plane};
use crate::image::leave::{Discard, leave};
use crate::objects::{Shelf, answer, give_nothing_to, give_to, held, refused, words};

/// `BI_BITFIELDS`。
const BITFIELDS: u32 = 3;

/// DIB を指す絵の `GdipGetImageFlags`。番号の色なら [`INDEXED_DIB_FLAGS`]。
const DIB_FLAGS: u32 = 0x0005_2010;
const INDEXED_DIB_FLAGS: u32 = 0x0005_2012;
// 見出しの 1 メートルあたりの画素が縦横とも正の DIB には [`REAL_DPI`] も付き、解像度は画面のまま (guest/gdipimx.golden)。

/// GDI+ が画素を持つ絵の、幅と高さの最大。
pub const MOST_SIDE: u32 = 0x01ff_ffff;

/// 確保を待つ画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Making {
    /// 確保できたら `scan0` を入れる画素の並び。
    plane: Plane,
    /// 出力先。
    out: HandleOut,
}

/// 画素を持つ並び `format`、幅と高さ `size` の画素の、行の幅と全体のバイト数。並びに画素の大きさが無いか、幅か高さが 0 か
/// [`MOST_SIDE`] を超えるか、[`packed_size`] が拒めば `None`。
pub(crate) fn owned_size(format: PixelFormat, size: Size<u32>) -> Option<(u32, u32)> {
    let sides = 1..=MOST_SIDE;
    if !format.has_size() || !sides.contains(&size.width) || !sides.contains(&size.height) {
        return None;
    }
    packed_size(format, size)
}

/// 画素 `plane` を使う絵を作って、ポインタを `out` へ書く。
fn add_image(state: State<'_>, plane: Plane, owned: bool, out: HandleOut) -> Result<Answer, Halt> {
    let State { made, images, sheets, mut guest, .. } = state;
    let Some(sheet) = sheets.add(plane, Palette::of(plane.format), owned) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
    give_to(Shelf { made, table: images }, &mut guest, Image::of(sheet), out)
}

/// `GdipCreateBitmapFromGdiDib(BITMAPINFO, 画素, 出力先)`。画素は呼び元のものを使う (guest/gdiprd.golden)。
///
/// # 契約
/// - 拒む: 40 バイトの見出しでないか、負の幅か、圧縮した画素 (BITFIELDS を除く) か、パレットの数が多すぎれば `UnmeasuredDib`、番号が尽きれば `ObjectsRunOut`、読めないか書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized。どれかが NULL か、幅か高さが 0 か、1 画素のビット数が 1、4、8、16、24、32 でないか、BITFIELDS なら InvalidParameter で出力先に触れない。他は画素を指す絵を渡して Ok @test(sake::guests gdiprd::the_default_host_matches_windows)
pub fn create_from_gdi_dib(mut state: State<'_>, (info, bits, out): (Va, Va, HandleOut)) -> Result<Answer, Halt> {
    if !state.running {
        return Ok(answer(Status::NotInitialized));
    }
    if info.get() == 0 || bits.get() == 0 || out.at().get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let refused = || Halt::Refused(GdiplusCase::UnmeasuredDib.into());
    let [size, width, height, planes_bits, compression] = words::<5>(&mut state.guest, info)?;
    let [used] = words::<1>(&mut state.guest, info.wrapping_add(32))?;
    let per_meter = words::<2>(&mut state.guest, info.wrapping_add(24))?;
    if size != 40 || width.cast_signed() < 0 {
        return Err(refused());
    }
    let Some((plane, colors)) = dib_plane(Dib { width, height: height.cast_signed(), bits: planes_bits >> 16, at: bits.get() }) else { return Ok(answer(Status::InvalidParameter)) };
    if compression == BITFIELDS {
        return Ok(answer(Status::InvalidParameter));
    }
    if compression != 0 || used > colors {
        return Err(refused());
    }
    let mut palette = Palette::of(plane.format);
    if colors > 0 {
        let count = if used == 0 { colors } else { used };
        let mut read = Vec::new();
        let mut at = info.wrapping_add(40);
        for _ in 0..count {
            let [quad] = words::<1>(&mut state.guest, at)?;
            read.push(quad | 0xff00_0000);
            at = at.wrapping_add(4);
        }
        (palette.flags, palette.colors) = (0, read);
    }
    let State { made, images, sheets, mut guest, .. } = state;
    let Some(sheet) = sheets.add(plane, palette, false) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
    if let Some(sheet) = sheets.held.get_mut(&sheet) {
        let flags = if colors > 0 { INDEXED_DIB_FLAGS } else { DIB_FLAGS };
        let real = per_meter.into_iter().all(|pels| pels.cast_signed() > 0);
        sheet.flags = if real { flags | REAL_DPI } else { flags };
    }
    give_to(Shelf { made, table: images }, &mut guest, Image::of(sheet), out)
}

/// `GdipCreateBitmapFromScan0(幅, 高さ, 行の幅, 色の並び, 画素, 出力先)`。
///
/// # 契約
/// - 拒む: 画素があって幅か高さが負なら `NegativeSize`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL か、画素があって行の幅が 0 なら InvalidParameter で出力先に触れない。並びが GDI+ に無いか、画素があって幅か高さが 0 か行の幅が 4 の倍数でないか、画素が無くて画素の大きさが決まらなければ、NULL を書いて InvalidParameter。画素があれば、それを使う絵のポインタを書いて Ok。無ければ全て 0 の画素を確保して絵のポインタを書いて Ok で、確保できなければ NULL を書いて最後のエラーは ERROR_NOT_ENOUGH_MEMORY の InvalidParameter @test(sake_gdiplus_core::image::calls::tests::an_image_is_made_shared_and_left)
pub struct Create;

impl Operation for Create {
    type Args = (Extent, Extent, DataLength, Number, Va, HandleOut);
    type State<'a> = State<'a>;
    type Ask = Allocate;
    type Next = Making;

    fn start(mut state: State<'_>, (width, height, stride, code, scan0, out): Self::Args) -> Result<Step<Allocate, Making>, Halt> {
        if let Some(status) = refused(state.running, &[out.at()]) {
            return Ok(Step::Done(answer(status)));
        }
        let owned = scan0.get() == 0;
        if !owned && stride.0 == 0 {
            return Ok(Step::Done(answer(Status::InvalidParameter)));
        }
        let Some(format) = PixelFormat::of(code.0) else { return Ok(Step::Done(give_nothing_to(&mut state.guest, Status::InvalidParameter, out)?)) };
        let size = Size { width: width.0.cast_unsigned(), height: height.0.cast_unsigned() };
        if owned {
            return owned_image(state, format, size, out);
        }
        match given(Size { width: width.0, height: height.0 }, stride.0) {
            Given::Invalid => Ok(Step::Done(give_nothing_to(&mut state.guest, Status::InvalidParameter, out)?)),
            Given::Negative => Err(Halt::Refused(GdiplusCase::NegativeSize.into())),
            Given::Fine => {
                let plane = Plane { format, width: size.width, height: size.height, stride: stride.0, scan0: scan0.get() };
                Ok(Step::Done(add_image(state, plane, false, out)?))
            }
        }
    }

    fn resume(state: State<'_>, next: Making, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Making>, Halt> {
        made(state, next, reply)
    }
}

/// 確保した画素を使う絵を作る。
fn made(state: State<'_>, next: Making, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Making>, Halt> {
    let out = next.out;
    with_block(state, (reply, out), |state, block| Ok(Step::Done(add_image(state, Plane { scan0: block, ..next.plane }, true, out)?)))
}

/// 確保の答えの画素のブロックを覚えて `then` を続ける。確保できなければ NULL を `out` へ書いて、最後のエラーは
/// ERROR_NOT_ENOUGH_MEMORY の InvalidParameter。
pub(crate) fn with_block<'a, T>(mut state: State<'a>, (reply, out): (Option<Vec<u32>>, HandleOut), then: impl FnOnce(State<'a>, u32) -> Result<Step<Allocate, T>, Halt>) -> Result<Step<Allocate, T>, Halt> {
    let Some(block) = reply.and_then(|blocks| blocks.first().copied()) else {
        give_nothing_to(&mut state.guest, Status::InvalidParameter, out)?;
        return Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, Status::InvalidParameter.code())));
    };
    state.pixels.insert(block);
    then(state, block)
}

/// 全て 0 の、GDI+ が画素を持つ絵を作るために、画素の確保を頼む。画素の大きさが決まらなければ NULL を `out` へ書く。
fn owned_image(mut state: State<'_>, format: PixelFormat, size: Size<u32>, out: HandleOut) -> Result<Step<Allocate, Making>, Halt> {
    let Some((stride, bytes)) = owned_size(format, size) else {
        return Ok(Step::Done(give_nothing_to(&mut state.guest, Status::InvalidParameter, out)?));
    };
    let plane = Plane { format, width: size.width, height: size.height, stride, scan0: 0 };
    Ok(Step::Ask(Allocate(vec![bytes]), Making { plane, out }))
}

/// `GdipCreateBitmapFromGraphics(幅, 高さ, 描く先, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 描く先か出力先が NULL なら InvalidParameter で出力先に触れない。画素の大きさが決まらなければ NULL を書いて InvalidParameter、他は、不透明度を掛けた 32 ビットの色の、全て 0 の絵のポインタを書いて Ok で、確保できなければ NULL を書いて最後のエラーは ERROR_NOT_ENOUGH_MEMORY の InvalidParameter @test(sake_gdiplus_core::image::calls::tests::a_bitmap_is_made_for_a_graphics)
pub struct CreateFromGraphics;

impl Operation for CreateFromGraphics {
    type Args = (Extent, Extent, GpGraphics, HandleOut);
    type State<'a> = State<'a>;
    type Ask = Allocate;
    type Next = Making;

    fn start(state: State<'_>, (width, height, graphics, out): Self::Args) -> Result<Step<Allocate, Making>, Halt> {
        if out.at().get() == 0 {
            return Ok(Step::Done(answer(Status::InvalidParameter)));
        }
        if let Err(status) = held(state.graphics, graphics.0)? {
            return Ok(Step::Done(answer(status)));
        }
        owned_image(state, PixelFormat::Pargb32, Size { width: width.0.cast_unsigned(), height: height.0.cast_unsigned() }, out)
    }

    fn resume(state: State<'_>, next: Making, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Making>, Halt> {
        made(state, next, reply)
    }
}

/// 後始末の頼みの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Discarded;

/// 画素の後始末があれば頼み、無ければ Ok で終わる。
pub(crate) const fn discarding(left: Option<Discard>) -> Step<Discard, Discarded> {
    match left {
        Some(discard) => Step::Ask(discard, Discarded),
        None => discarded(),
    }
}

/// 後始末が済んだ答え。
pub(crate) const fn discarded() -> Step<Discard, Discarded> {
    Step::Done(answer(Status::Ok))
}

/// `GdipDisposeImage(絵)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 絵が NULL なら InvalidParameter、他は消して Ok。分け合う絵が残らなければ画素の後始末を頼む。貸し出していてもよい @test(sake_gdiplus_core::image::calls::tests::an_image_is_made_shared_and_left)
pub struct Dispose;

impl Operation for Dispose {
    type Args = (GpImage,);
    type State<'a> = State<'a>;
    type Ask = Discard;
    type Next = Discarded;

    fn start(state: State<'_>, (image,): Self::Args) -> Result<Step<Discard, Discarded>, Halt> {
        let sheet = match held(state.images, image.0)? {
            Ok(image) => image.sheet,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        state.images.remove(&image.0);
        Ok(discarding(leave(state.sheets, state.pixels, sheet).map_err(Halt::Broken)?))
    }

    fn resume(_: State<'_>, _: Discarded, (): ()) -> Result<Step<Discard, Discarded>, Halt> {
        Ok(discarded())
    }
}
