//! GDI のビットマップから作る絵 (guest/gdiphfb.golden)。画素は下から上の行に並ぶ写しで、行の幅は負の数。

use sake_gdi32_core::bitmapbits::Table;
use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::mono;
use sake_gdi32_core::state::{Bitmap, Device, Dib, Format};
use sake_gdi32_core::surface::Depth;
use sake_gdiplus_rules::brush::Image;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::gdi::{self, HANDLE_FLAGS, Row, indexed_colors, padded_row};
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::status::Status;
use sake_geom::Size;
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{Hbitmap, Hpalette};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::State;
use crate::image::create::{owned_size, with_block};
use crate::image::leave::lost;
use crate::objects::{Shelf, answer, give, give_nothing, refused};

/// `GdipCreateBitmapFromHBITMAP` の借りる状態。
pub struct FromGdi<'a> {
    /// 絵と画素とゲストのメモリ。
    pub image: State<'a>,
    /// GDI のビットマップの表。
    pub gdi: &'a mut dyn Table,
}

/// 画素のメモリを確保した後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 作る絵の画素の並び (`scan0` はまだ 0)。
    plane: Plane,
    /// 画素を写すビットマップ。
    bitmap: u32,
    /// 出力先の番地。
    out: u32,
}

/// 絵の色の並びと色表。画素を持たないビットマップなら断る。
fn shape(bitmap: &Bitmap) -> Result<(PixelFormat, Size<u32>, Palette), Halt> {
    let (width, height) = bitmap.size();
    let (format, palette) = match bitmap {
        Bitmap::Dib(dib) => dib_shape(dib),
        Bitmap::Device(Device { format: Format::Screen, .. }) => (PixelFormat::Rgb32, Palette::default()),
        Bitmap::Device(Device { format: Format::Mono, .. }) => (PixelFormat::Index1, Palette { flags: 0, colors: vec![0xff00_0000, 0xffff_ffff] }),
        Bitmap::Default | Bitmap::Artwork(_) => return Err(Halt::Refused(GdiplusCase::UnmeasuredBitmap.into())),
    };
    Ok((format, Size { width, height }, palette))
}

/// DIB の深さに当たる絵の色の並びと色表。
fn dib_shape(dib: &Dib) -> (PixelFormat, Palette) {
    let indexed = |format, depth| (format, Palette { flags: 0, colors: indexed_colors(&dib.palette, depth) });
    match dib.layout.depth() {
        Depth::Indexed1 => indexed(PixelFormat::Index1, gdi::Depth::One),
        Depth::Indexed4 => indexed(PixelFormat::Index4, gdi::Depth::Four),
        Depth::Indexed8 => indexed(PixelFormat::Index8, gdi::Depth::Eight),
        Depth::Rgb555 => (PixelFormat::Rgb555, Palette::default()),
        Depth::Rgb565 => (PixelFormat::Rgb565, Palette::default()),
        Depth::Rgb24 => (PixelFormat::Rgb24, Palette::default()),
        Depth::Rgb32 => (PixelFormat::Rgb32, Palette::default()),
    }
}

/// `GdipCreateBitmapFromHBITMAP(ビットマップ, パレット, 出力先)`。
///
/// # 契約
/// - 拒む: パレットが NULL でなければ `BitmapPalette`、既定のビットマップと Windows の絵の写しは `UnmeasuredBitmap`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter で出力先に触れない。ビットマップでなければ NULL を書いて Win32Error。他は、画素を写した絵のポインタを書いて Ok で、画素の確保に失敗すれば NULL を書いて最後のエラーは ERROR_NOT_ENOUGH_MEMORY の InvalidParameter @test(sake::guests gdiphfb::the_default_host_matches_windows)
pub struct CreateFromBitmap;

impl Operation for CreateFromBitmap {
    type Args = (Hbitmap, Hpalette, Va);
    type State<'a> = FromGdi<'a>;
    type Ask = Allocate;
    type Next = Reading;

    fn start(state: FromGdi<'_>, (bitmap, palette, out): Self::Args) -> Result<Step<Allocate, Reading>, Halt> {
        let FromGdi { image: mut state, gdi } = state;
        if let Some(status) = refused(state.running, &[out]) {
            return Ok(Step::Done(answer(status)));
        }
        let Some(found) = gdi.bitmap(Hgdi(bitmap.0)) else {
            return Ok(Step::Done(give_nothing(&mut state.guest, Status::Win32Error, out)?));
        };
        if palette.0 != 0 {
            return Err(Halt::Refused(GdiplusCase::BitmapPalette.into()));
        }
        let (format, size, _) = shape(found)?;
        let Some((stride, bytes)) = owned_size(format, size) else { return Err(Halt::Refused(GdiplusCase::HugeImage.into())) };
        let plane = Plane { format, width: size.width, height: size.height, stride, scan0: 0 };
        Ok(Step::Ask(Allocate(vec![bytes]), Reading { plane, bitmap: bitmap.0, out: out.get() }))
    }

    fn resume(state: FromGdi<'_>, next: Reading, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Reading>, Halt> {
        let FromGdi { image, gdi } = state;
        let out = Va::new(next.out);
        with_block(image, (reply, HandleOut::narrow(out)), |mut state, block| {
            let Some(found) = gdi.bitmap(Hgdi(next.bitmap)) else { return Err(Halt::Broken(lost())) };
            let (_, _, palette) = shape(found)?;
            let rows = Rows { bitmap: found, plane: next.plane };
            let plane = bottom_up(next.plane, block);
            rows.copy(&mut state.guest, &plane)?;
            Ok(Step::Done(hold(state, (plane, palette, block), out)?))
        })
    }
}

/// 上から下の並び `plane` の絵の画素を、ブロック `block` に下の行から置く並び。
pub(crate) const fn bottom_up(plane: Plane, block: u32) -> Plane {
    let first = block.wrapping_add(plane.height.wrapping_sub(1).wrapping_mul(plane.stride));
    Plane { stride: plane.stride.wrapping_neg(), scan0: first, ..plane }
}

/// GDI のビットマップの印を持つ、ブロック `block` の画素の絵を作って、ポインタを `out` へ書く。
pub(crate) fn hold(state: State<'_>, (plane, palette, block): (Plane, Palette, u32), out: Va) -> Result<Answer, Halt> {
    let State { made, images, sheets, mut guest, .. } = state;
    let Some(sheet) = sheets.add(plane, palette, true) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
    if let Some(held) = sheets.held.get_mut(&sheet) {
        (held.block, held.flags) = (Some(block), HANDLE_FLAGS | plane.format.image_flags());
    }
    give(Shelf { made, table: images }, &mut guest, Image::of(sheet), out)
}

/// 写す元のビットマップと、作る絵の並び。
struct Rows<'a> {
    bitmap: &'a Bitmap,
    plane: Plane,
}

impl Rows<'_> {
    /// 上から順の全ての行を、絵の並び `to` に写す。
    fn copy(&self, guest: &mut Guest<'_>, to: &Plane) -> Result<(), Halt> {
        let stride = sake_num::host_len(self.plane.stride);
        let used = self.plane.width.wrapping_mul(self.plane.format.bits());
        for y in 0..self.plane.height {
            let given = self.row(guest, y)?;
            let line = padded_row(&given, Row { stride, used });
            guest.write(crate::image::sole::place(to, 0, y), &line)?;
        }
        Ok(())
    }

    /// 上から `y` 行目の画素のバイト。
    fn row(&self, guest: &mut Guest<'_>, y: u32) -> Result<Vec<u8>, Halt> {
        match self.bitmap {
            Bitmap::Dib(dib) => {
                let line = if dib.layout.top_down() { y } else { self.plane.height.wrapping_sub(1).wrapping_sub(y) };
                let at = dib.bits.get().wrapping_add(line.wrapping_mul(dib.layout.stride()));
                Ok(guest.read_vec(Va::new(at), self.plane.span(self.plane.width))?)
            }
            Bitmap::Device(device) => Ok(device_row(device, y)),
            Bitmap::Default | Bitmap::Artwork(_) => Err(Halt::Refused(GdiplusCase::UnmeasuredBitmap.into())),
        }
    }
}

/// 装置のビットマップの上から `y` 行目の画素のバイト。
fn device_row(device: &Device, y: u32) -> Vec<u8> {
    let width = sake_num::host_len(device.width);
    let from = width.saturating_mul(sake_num::host_len(y));
    match device.format {
        Format::Screen => device.every_raw().iter().skip(from).take(width).flat_map(|raw| raw.to_le_bytes()).collect(),
        Format::Mono => {
            let pixels: Vec<_> = device.pixels.iter().skip(from).take(width).copied().collect();
            let mut line = vec![0; sake_num::host_len(device.width.div_ceil(8))];
            mono::pack(&pixels, &mut line);
            line
        }
    }
}
