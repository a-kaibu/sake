//! 絵の一つの画素を読み書きする関数と、パレットを替える関数。どの関数も最後のエラーを変えない (guest/gdipbmp.golden)。

use sake_gdiplus_rules::pixel::convert;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::pixel::spot::{pixel, set_pixel};
use sake_gdiplus_rules::status::Status;
use sake_num::host_len;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{Color, Coord, GpImage};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::image::calls::State;
use crate::image::leave::lost;
use crate::image::sole::{Job, Splitting, begin, finish, place};
use crate::objects::{answer, held, rows};

/// パレットの色の数の最大。
const MOST_COLORS: u32 = 256;

/// 画素 `at` を含むバイトの番地と、その中の画素の位置と、バイトの並び。画素が絵の外か、画素に大きさが無ければ `None`。
fn bytes_of(guest: &mut Guest<'_>, plane: &Plane, (x, y): (u32, u32)) -> Result<Option<(Va, u32, Vec<u8>)>, Halt> {
    if x >= plane.width || y >= plane.height || !plane.format.has_size() {
        return Ok(None);
    }
    let (_, index) = plane.byte_of(sake_geom::Point { x, y });
    let at = place(plane, x, y);
    let bytes = guest.read_vec(at, plane.span(1))?;
    Ok(Some((at, index, bytes)))
}

/// 画素 `at` に色 `color` を、画素の並びに直して書く。
///
/// # 契約
/// - 拒む: 触れられなければ access violation
/// - 後: 画素が絵の外か、色の並びが灰色・四色・決まっていないなら InvalidParameter、他は書いて Ok @test(sake_gdiplus_core::image::calls::tests::write::a_pixel_is_put_and_read_back)
pub(crate) fn put(guest: &mut Guest<'_>, plane: &Plane, palette: &Palette, at: (u32, u32), color: u32) -> Result<Answer, Halt> {
    let Some(value) = convert::value_of(plane.format, color.to_le_bytes(), |color| palette.nearest(plane.format, color)) else { return Ok(answer(Status::InvalidParameter)) };
    let Some((address, index, mut bytes)) = bytes_of(guest, plane, at)? else { return Ok(answer(Status::InvalidParameter)) };
    if set_pixel(plane.format, &mut bytes, index, value).is_none() {
        return Ok(answer(Status::InvalidParameter));
    }
    guest.write(address, &bytes)?;
    Ok(answer(Status::Ok))
}

/// `GdipBitmapGetPixel(絵, x, y, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、画素に触れられないか書けなければ access violation
/// - 後: 絵か出力先が NULL か、画素が絵の外か、色の並びが灰色・四色・決まっていないなら InvalidParameter、貸し出していれば WrongState (か Win32Error) で、出力先に触れない。他は不透明度を掛けない色を書いて Ok。色の並びで拒むとき、Windows の出力先の値は実行ごとに変わるので、答えの一部としない。分け合う画素は分けない @test(sake_gdiplus_core::image::calls::tests::write::a_pixel_is_put_and_read_back)
pub fn get_pixel(mut state: State<'_>, (image, x, y, out): (GpImage, Coord, Coord, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let sheet = match held(state.images, image.0)? {
        Ok(found) => match state.sheets.held.get(&found.sheet) {
            Some(sheet) => sheet,
            None => return Err(Halt::Broken(lost())),
        },
        Err(status) => return Ok(answer(status)),
    };
    if sheet.loan.is_some() {
        return Ok(answer(sheet.busy));
    }
    let plane = sheet.plane;
    let palette = if plane.format.indexed() { sheet.palette.clone() } else { Palette::default() };
    let Some((_, index, bytes)) = bytes_of(&mut state.guest, &plane, (x.0.cast_unsigned(), y.0.cast_unsigned()))? else { return Ok(answer(Status::InvalidParameter)) };
    let color = pixel(plane.format, &bytes, index).and_then(|value| convert::color_of(plane.format, value, &palette));
    let Some(color) = color else { return Ok(answer(Status::InvalidParameter)) };
    state.guest.write(out, &color)?;
    Ok(answer(Status::Ok))
}

/// `GdipBitmapSetPixel(絵, x, y, 色)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、呼び元の画素が大き過ぎる写しは `HugeImage`、触れられなければ access violation
/// - 後: 絵が NULL なら InvalidParameter。他は、拒むときも先に画素を分け、貸し出していれば WrongState (か Win32Error)、画素が絵の外か、色の並びが灰色・四色・決まっていないなら InvalidParameter、他は絵の色の並びに直して書いて Ok @test(sake_gdiplus_core::image::calls::tests::write::a_pixel_is_put_and_read_back) @test(sake_gdiplus_core::image::calls::tests::write::a_shared_image_is_split_before_writing)
pub struct PutPixel;

impl Operation for PutPixel {
    type Args = (GpImage, Coord, Coord, Color);
    type State<'a> = State<'a>;
    type Ask = Allocate;
    type Next = Splitting;

    fn start(state: State<'_>, (image, x, y, color): Self::Args) -> Result<Step<Allocate, Splitting>, Halt> {
        begin(state, image.0, Job::Pixel { x: x.0.cast_unsigned(), y: y.0.cast_unsigned(), color: color.0 })
    }

    fn resume(state: State<'_>, next: Splitting, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Splitting>, Halt> {
        finish(state, next, reply)
    }
}

/// `GdipSetImagePalette(絵, パレット)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、呼び元の画素が大き過ぎる写しは `HugeImage`、触れられなければ access violation
/// - 後: 絵かパレットが NULL か、色の数が 1 から 256 でなければ InvalidParameter。他は画素を分け、色の並びと色の数を照らさず、貸し出していても替えて Ok @test(sake_gdiplus_core::image::calls::tests::write::a_palette_is_replaced)
pub struct SetPalette;

impl Operation for SetPalette {
    type Args = (GpImage, Va);
    type State<'a> = State<'a>;
    type Ask = Allocate;
    type Next = Splitting;

    fn start(mut state: State<'_>, (image, palette): Self::Args) -> Result<Step<Allocate, Splitting>, Halt> {
        if image.0 == 0 || palette.get() == 0 {
            return Ok(Step::Done(answer(Status::InvalidParameter)));
        }
        let [flags, count] = state.guest.words::<2>(palette)?;
        if !(1..=MOST_COLORS).contains(&count) {
            return Ok(Step::Done(answer(Status::InvalidParameter)));
        }
        let colors = rows::<1>(&mut state.guest, palette.wrapping_add(8), host_len(count))?.as_flattened().to_vec();
        begin(state, image.0, Job::Palette { flags, colors })
    }

    fn resume(state: State<'_>, next: Splitting, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Splitting>, Halt> {
        finish(state, next, reply)
    }
}
