//! 絵から作るアイコン (guest/gdiphbi.golden)。色の面は不透明度を掛けた 32 ビットの画素。

use sake_gdiplus_rules::pixel::convert::{self, Way};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::spot::pixel;
use sake_gdiplus_rules::status::Status;
use sake_geom::Size;
use sake_user32_core::iconres::Icons;
use sake_user32_core::iconshown::made_of;
use sake_winapi::args::GpImage;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::image::calls::{State, unlent};
use crate::image::leave::lost;
use crate::image::sole::place;
use crate::objects::{answer, refused};

/// `GdipCreateHICONFromBitmap` の借りる状態。
pub struct ToIcon<'a> {
    /// 絵と画素とゲストのメモリ。
    pub image: State<'a>,
    /// アイコンを置く user32 の表。
    pub icons: &'a mut dyn Icons,
}

/// アイコンにする色の並びを実機で測ったか。
const fn measured(format: PixelFormat) -> bool {
    format.indexed()
        || matches!(format, PixelFormat::Rgb555 | PixelFormat::Rgb565 | PixelFormat::Argb1555 | PixelFormat::Rgb24 | PixelFormat::Rgb32 | PixelFormat::Argb32 | PixelFormat::Pargb32 | PixelFormat::Argb64)
}

/// `GdipCreateHICONFromBitmap(絵, HICON の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、測っていない色の並びは `IconFormat`、ハンドルが尽きれば `ObjectsRunOut`、画素に触れられないか書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、絵か出力先が NULL なら InvalidParameter、貸し出していれば WrongState (か Win32Error) で、出力先に触れない。他は、不透明度を掛けた画素を色の面に持ち、不透明度が 255 でない画素を AND の面の 1 にした、熱点が中央のアイコンのハンドルを書いて Ok @test(sake::guests gdiphbi::the_default_host_matches_windows)
pub fn create(state: ToIcon<'_>, (image, out): (GpImage, Va)) -> Result<Answer, Halt> {
    let ToIcon { image: mut state, icons } = state;
    if let Some(status) = refused(state.running, &[out]) {
        return Ok(answer(status));
    }
    let (plane, palette) = match unlent(state.images, state.sheets, image.0)? {
        Ok(sheet) if measured(sheet.plane.format) => (sheet.plane, sheet.palette.clone()),
        Ok(_) => return Err(Halt::Refused(GdiplusCase::IconFormat.into())),
        Err(status) => return Ok(answer(status)),
    };
    let mut colors = Vec::new();
    for line in 0..plane.height {
        let row = state.guest.read_vec(place(&plane, 0, line), plane.span(plane.width))?;
        for index in 0..plane.width {
            let value = pixel(plane.format, &row, index).and_then(|value| convert::turned(Way::Read, (plane.format, &palette), PixelFormat::Pargb32, value, |_| None));
            let Some(value) = value.and_then(|value| u32::try_from(value).ok()) else { return Err(Halt::Broken(lost())) };
            colors.push(value);
        }
    }
    let size = Size { width: plane.width, height: plane.height };
    let Some(handle) = icons.keep(true, made_of(size, colors)) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
    state.guest.write(out, &handle.to_le_bytes())?;
    Ok(answer(Status::Ok))
}
