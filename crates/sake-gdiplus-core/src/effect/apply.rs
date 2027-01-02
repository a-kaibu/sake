//! 絵に効果を掛ける処理。

use sake_gdiplus_rules::effect::Blur;
use sake_gdiplus_rules::effect::blur::{Area, blur};
use sake_gdiplus_rules::pixel::convert::{self, Way};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::pixel::spot::{pixel, set_pixel};
use sake_gdiplus_rules::status::Status;
use sake_num::host_len;
use sake_ordered::BTreeMap;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{Bool32, GpEffect, GpImage};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::{State, keyed};
use crate::image::sole::{Job, Waiting, begin, finish, place};
use crate::objects::{answer, held};

#[cfg(test)]
mod tests;

/// 効果を掛ける関数の借りる状態。
pub struct Applying<'a> {
    /// 絵の状態。
    pub image: State<'a>,
    /// 効果の表。
    pub effects: &'a BTreeMap<u32, Blur>,
}

fn unmeasured() -> Halt {
    Halt::Refused(GdiplusCase::UnmeasuredEffect.into())
}

/// 長方形 `[左, 上, 右, 下]` の、幅 `width` 高さ `height` の絵と重なる部分の `[左, 上, 幅, 高さ]`。重ならなければ `None`。
fn overlap([left, top, right, bottom]: [u32; 4], (width, height): (u32, u32)) -> Option<[u32; 4]> {
    let clip = |value: u32, most: u32| value.cast_signed().clamp(0, most.cast_signed()).cast_unsigned();
    let (left, right) = (clip(left, width), clip(right, width));
    let (top, bottom) = (clip(top, height), clip(bottom, height));
    (left < right && top < bottom).then(|| [left, top, right.saturating_sub(left), bottom.saturating_sub(top)])
}

/// 縦の畳み込みが書く行の数。Windows は、行の幅 (画素) の刻みで行数を数える。ARGB の画素はそのまま、他は ARGB の写しを使う。
fn rows_down(plane: &Plane, height: u32) -> u32 {
    let stride = if plane.format == PixelFormat::Argb32 { plane.stride.cast_signed() / 4 } else { plane.width.cast_signed() };
    match u32::try_from(stride) {
        Ok(stride) => height.div_ceil(stride.max(1)),
        Err(_) => height,
    }
}

/// 画素 `plane` の `area` (左, 上, 幅, 高さ) を `params` でぼかす。
///
/// # 契約
/// - 拒む: 触れられなければ access violation
/// - 後: 長方形の画素を ARGB で読み、ぼかして元の並びに書いて Ok @test(sake_gdiplus_core::effect::apply::tests::a_region_is_blurred_in_place)
pub(crate) fn run(guest: &mut Guest<'_>, plane: &Plane, params: Blur, [left, top, width, height]: [u32; 4]) -> Result<Answer, Halt> {
    let none = Palette::default();
    let (across, down) = (host_len(width), host_len(height));
    let mut rows = Vec::with_capacity(down);
    let mut pixels = Vec::with_capacity(across.saturating_mul(down));
    for y in top..top.saturating_add(height) {
        let at = place(plane, left, y);
        let bytes = guest.read_vec(at, plane.span(width))?;
        for x in 0..width {
            let value = pixel(plane.format, &bytes, x).and_then(|value| convert::turned(Way::Read, (plane.format, &none), PixelFormat::Argb32, value, |_| None));
            let Some(value) = value else { return Err(unmeasured()) };
            let [a, b, c, d, ..] = value.to_le_bytes();
            pixels.push(u32::from_le_bytes([a, b, c, d]));
        }
        rows.push((at, bytes));
    }
    let mut area = Area { pixels, width: across, rows_down: host_len(rows_down(plane, height)) };
    blur(&mut area, params);
    for ((at, mut bytes), row) in rows.into_iter().zip(area.pixels.chunks_exact(across.max(1))) {
        for (x, &color) in (0..width).zip(row) {
            let value = convert::turned(Way::Write, (PixelFormat::Argb32, &none), plane.format, color.into(), |_| None);
            let Some(value) = value else { return Err(unmeasured()) };
            if set_pixel(plane.format, &mut bytes, x, value).is_none() {
                return Err(unmeasured());
            }
        }
        guest.write(at, &bytes)?;
    }
    Ok(answer(Status::Ok))
}

/// 掛ける長方形。`None` は掛ける画素が無い。
fn wanted(guest: &mut Guest<'_>, rect: Va, size: (u32, u32)) -> Result<Option<[u32; 4]>, Halt> {
    let words = if rect.get() == 0 { [0, 0, size.0, size.1] } else { guest.words::<4>(rect)? };
    Ok(overlap(words, size))
}

/// `GdipBitmapApplyEffect(絵, 効果, 長方形, 補助データを使うか, 補助データ, その大きさ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、NULL の効果・貸し出している絵・測っていない色の並びは `UnmeasuredEffect`、触れられなければ access violation
/// - 後: 絵が NULL なら InvalidParameter。他は、補助データを使うなら NULL と 0 を書き、長方形と絵の重なる画素だけをぼかして Ok。画素を分け合っていれば先に分ける @test(sake_gdiplus_core::effect::apply::tests::a_region_is_blurred_in_place)
pub struct BitmapApplyEffect;

impl Operation for BitmapApplyEffect {
    type Args = (GpImage, GpEffect, Va, Bool32, WordOut, Va);
    type State<'a> = Applying<'a>;
    type Ask = Allocate;
    type Next = Waiting;

    fn start(state: Applying<'_>, (image, effect, rect, aux, data, size): Self::Args) -> Result<Step<Allocate, Waiting>, Halt> {
        let Applying { image: mut pixels, effects } = state;
        if image.0 == 0 {
            return Ok(Step::Done(answer(Status::InvalidParameter)));
        }
        if effect.0 == 0 {
            return Err(unmeasured());
        }
        let params = match held(effects, effect.0)? {
            Ok(params) => *params,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        let (_, sheet) = match keyed(pixels.images, pixels.sheets, image.0)? {
            Ok(found) => found,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        let plane = sheet.plane;
        let measured = matches!(plane.format, PixelFormat::Rgb24 | PixelFormat::Rgb32 | PixelFormat::Argb32 | PixelFormat::Pargb32);
        if !measured || sheet.loan.is_some() {
            return Err(unmeasured());
        }
        if aux.0 != 0 {
            if data.at().get() == 0 || size.get() == 0 {
                return Err(unmeasured());
            }
            pixels.guest.write(data.at(), &data.encoded(0))?;
            pixels.guest.write(size, &0u32.to_le_bytes())?;
        }
        match wanted(&mut pixels.guest, rect, (plane.width, plane.height))? {
            Some(area) => begin(pixels, image.0, Job::Blur { params, area }),
            None => Ok(Step::Done(answer(Status::Ok))),
        }
    }

    fn resume(state: Applying<'_>, next: Waiting, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Waiting>, Halt> {
        finish(state.image, next, reply)
    }
}
