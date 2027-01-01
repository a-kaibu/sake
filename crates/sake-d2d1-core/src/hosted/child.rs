//! ID2D1RenderTarget::CreateCompatibleRenderTarget。

use sake_num::{Absent, OrAbsent as _};
use sake_vector::form::{Extent, Wish};
use sake_winapi::args::Flags;

use super::*;

/// D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_GDI_COMPATIBLE。
const CHILD_OPTIONS: u32 = 1;

/// 番地 `from` の 2 語。NULL なら `None`。
fn optional(guest: &mut Guest<'_>, from: Va) -> Result<Option<[u32; 2]>, Halt> {
    if from.get() == 0 { Ok(None) } else { words::<2>(guest, from).map(Some) }
}

/// ID2D1RenderTarget::CreateCompatibleRenderTarget。
pub struct CreateCompatibleRenderTarget;

impl Operation for CreateCompatibleRenderTarget {
    type Args = (ComObject, Va, Va, Va, Flags, Va);
    type State<'a> = Hosted<'a>;
    type Ask = Wanted;
    type Next = Resumed;

    /// # 契約
    /// - 拒む: 描画先でないか、面のビットマップに描く文脈か、NULL の出力先か、測っていない形式
    /// - 後: 大きさは [`form::extent`]、形式は [`form::child_format`] で、知らない選び方は E_INVALIDARG。誤りなら NULL を書く。他は同じ装置の描画先を作る @kani(d2d_child_formats) @test(sake_d2d1_core::hosted::tests::a_child_takes_its_parents_shape) @test(sake::guests d2dtarget::the_default_host_matches_windows)
    fn start(mut hosted: Hosted<'_>, (this, size, pixels, format, options, out): Self::Args) -> Stepped {
        let parent = target(&mut hosted, this.0)?;
        let (held, held_pixels, [across, down]) = (parent.format, parent.pixels, parent.dots);
        if matches!(parent.place, Place::Bound(_)) {
            return Err(refused(D2d1Case::UnmeasuredTarget));
        }
        given(&[out])?;
        let size = optional(&mut hosted.guest, size)?.map(|size| size.map(Real::from_bits));
        let pixels = optional(&mut hosted.guest, pixels)?;
        let [code, alpha] = optional(&mut hosted.guest, format)?.absent(Absent::Omitted, [0, 0]);
        let out = out.get();
        if options.0 & !CHILD_OPTIONS != 0 {
            return failed(&mut hosted, out, E_INVALIDARG);
        }
        let format = match form::child_format(held, form::Requested { code, alpha }).map_err(|case| refused(D2d1Case::from(case)))? {
            Ok(format) => format,
            Err(failure) => return failed(&mut hosted, out, failure),
        };
        let [wide, tall] = match size {
            Some(size) => size.map(Some),
            None => [None; 2],
        };
        let [width, height] = match pixels {
            Some(pixels) => pixels.map(Some),
            None => [None; 2],
        };
        let [held_width, held_height] = held_pixels;
        let sides = form::extent(Wish { dips: wide, pixels: width }, held_width, across)
            .and_then(|x| form::extent(Wish { dips: tall, pixels: height }, held_height, down).map(|y| [x, y]));
        let sides = match sides {
            Ok(sides) => sides,
            Err(failure) => return failed(&mut hosted, out, failure),
        };
        let (pixels, dots, scale) = (sides.map(|side: Extent| side.pixels), sides.map(|side| side.dots), sides.map(|side| side.scale));
        Ok(Step::Ask(Wanted::Child(Child { parent: this.0, pixels, scale, dots, format, gdi: options.0 == CHILD_OPTIONS }), Resumed::Made { out }))
    }

    fn resume(mut hosted: Hosted<'_>, next: Resumed, address: u32) -> Stepped {
        made(&mut hosted, next, address)
    }
}
