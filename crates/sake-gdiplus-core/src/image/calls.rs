//! 絵の大きさと色とパレットを尋ねる関数と、写す関数。

use sake_gdiplus_rules::brush::Image;
use sake_gdiplus_rules::graphics::Graphics;
use sake_gdiplus_rules::loaded::Resolution;
use sake_gdiplus_rules::pixel::plane::palette_bytes;
use sake_gdiplus_rules::status::Status;
use sake_num::{Absent, OrAbsent as _, host_len};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_winapi::args::{DataLength, GpImage};
use sake_winapi::guest::{Guest, Va};
use sake_vector::real::Real;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use crate::image::leave::{lost, share};
use crate::image::sheets::{Sheet, Sheets};
use crate::objects::{Shelf, answer, give_to, held, whole};

#[cfg(test)]
pub(crate) mod tests;

/// 絵の種類 (ImageTypeBitmap)。
const BITMAP: u32 = 1;

/// 絵の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// 渡した画素のブロック。
    pub pixels: &'a mut BTreeSet<u32>,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// 描く先の表。
    pub graphics: &'a BTreeMap<u32, Graphics>,
    /// 絵の表。
    pub images: &'a mut BTreeMap<u32, Image>,
    /// 画素の表。
    pub sheets: &'a mut Sheets,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    /// 短い間の借り直し。
    #[must_use]
    pub fn reborrow(&mut self) -> State<'_> {
        State { running: self.running, pixels: &mut *self.pixels, made: &mut *self.made, graphics: self.graphics, images: &mut *self.images, sheets: &mut *self.sheets, guest: self.guest.reborrow() }
    }
}

/// ポインタ `handle` の絵の画素の番号と画素。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: NULL なら InvalidParameter、他は番号と画素 @test(sake_gdiplus_core::image::calls::tests::an_image_tells_its_plane_and_palette)
pub(crate) fn keyed<'a>(images: &BTreeMap<u32, Image>, sheets: &'a Sheets, handle: u32) -> Result<Result<(u32, &'a Sheet), Status>, Halt> {
    match held(images, handle)? {
        Ok(image) => match sheets.held.get(&image.sheet) {
            Some(found) => Ok(Ok((image.sheet, found))),
            None => Err(Halt::Broken(lost())),
        },
        Err(status) => Ok(Err(status)),
    }
}

/// ポインタ `handle` の絵の、貸し出していない画素。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: NULL なら InvalidParameter、貸し出していれば WrongState (か Win32Error)、他は画素 @test(sake::guests gdiphbi::the_default_host_matches_windows)
pub(crate) fn unlent<'a>(images: &BTreeMap<u32, Image>, sheets: &'a Sheets, handle: u32) -> Result<Result<&'a Sheet, Status>, Halt> {
    Ok(keyed(images, sheets, handle)?.and_then(|(_, sheet)| if sheet.loan.is_some() { Err(sheet.busy) } else { Ok(sheet) }))
}

/// ポインタ `handle` の絵の解像度。
pub(crate) fn resolution_of(images: &BTreeMap<u32, Image>, sheets: &Sheets, handle: u32) -> Result<Result<Resolution, Status>, Halt> {
    match held(images, handle)? {
        Ok(image) => match sheets.held.get(&image.sheet) {
            Some(sheet) => Ok(Ok(image.set.absent(Absent::Unset, sheet.resolution))),
            None => Err(Halt::Broken(lost())),
        },
        Err(status) => Ok(Err(status)),
    }
}

/// `GdipGetImageHorizontalResolution(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 絵か出力先が NULL なら InvalidParameter、他は横の dpi を書いて Ok @test(sake::guests gdipres::the_default_host_matches_windows)
pub fn get_horizontal_resolution(mut state: State<'_>, args: (GpImage, Va)) -> Result<Answer, Halt> {
    tell_resolution(&mut state, args, 0)
}

/// `GdipGetImageVerticalResolution(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_horizontal_resolution`] の拒むもの
/// - 後: 絵か出力先が NULL なら InvalidParameter、他は縦の dpi を書いて Ok @test(sake::guests gdipres::the_default_host_matches_windows)
pub fn get_vertical_resolution(mut state: State<'_>, args: (GpImage, Va)) -> Result<Answer, Halt> {
    tell_resolution(&mut state, args, 1)
}

/// 解像度の `axis` (0 は横、1 は縦) を `out` へ書く。
fn tell_resolution(state: &mut State<'_>, (image, out): (GpImage, Va), axis: usize) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let resolution = match resolution_of(state.images, state.sheets, image.0)? {
        Ok(resolution) => resolution,
        Err(status) => return Ok(answer(status)),
    };
    let [across, down] = resolution.dots();
    let word = if axis == 0 { across } else { down };
    state.guest.write(out, &word.bits().to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipBitmapSetResolution(絵, 横の dpi, 縦の dpi)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 絵が NULL か、どちらかが正の数でなければ InvalidParameter。他はこの絵だけの解像度を替えて Ok (分け合う写しは変わらない。画素を貸し出していてもよい) @test(sake::guests gdipres::the_default_host_matches_windows)
pub fn set_resolution(state: State<'_>, (image, across, down): (GpImage, Real, Real)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.images, image.0)? {
        return Ok(answer(status));
    }
    if !(Real::ZERO.below(across) && Real::ZERO.below(down)) {
        return Ok(answer(Status::InvalidParameter));
    }
    if let Some(held) = state.images.get_mut(&image.0) {
        held.set = Some(Resolution::of_dots([across, down]));
    }
    Ok(answer(Status::Ok))
}

/// ポインタ `handle` の絵の画素。
fn sheet<'a>(images: &BTreeMap<u32, Image>, sheets: &'a Sheets, handle: u32) -> Result<Result<&'a Sheet, Status>, Halt> {
    Ok(keyed(images, sheets, handle)?.map(|(_, sheet)| sheet))
}

/// 絵の画素についての 32 ビットの答え `ask` を `out` へ書く。
fn tell(state: &mut State<'_>, (image, out): (GpImage, Va), ask: impl FnOnce(&Sheet) -> u32) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let word = match sheet(state.images, state.sheets, image.0)? {
        Ok(sheet) => ask(sheet),
        Err(status) => return Ok(answer(status)),
    };
    state.guest.write(out, &word.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipGetImageWidth(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 絵か出力先が NULL なら InvalidParameter、他は幅を書いて Ok @test(sake_gdiplus_core::image::calls::tests::an_image_tells_its_plane_and_palette)
pub fn get_image_width(mut state: State<'_>, args: (GpImage, Va)) -> Result<Answer, Halt> {
    tell(&mut state, args, |sheet| sheet.plane.width)
}

/// `GdipGetImageHeight(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 絵か出力先が NULL なら InvalidParameter、他は高さを書いて Ok @test(sake_gdiplus_core::image::calls::tests::an_image_tells_its_plane_and_palette)
pub fn get_image_height(mut state: State<'_>, args: (GpImage, Va)) -> Result<Answer, Halt> {
    tell(&mut state, args, |sheet| sheet.plane.height)
}

/// `GdipGetImagePixelFormat(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 絵か出力先が NULL なら InvalidParameter、他は画素の並びの番号を書いて Ok @test(sake_gdiplus_core::image::calls::tests::an_image_tells_its_plane_and_palette)
pub fn get_image_pixel_format(mut state: State<'_>, args: (GpImage, Va)) -> Result<Answer, Halt> {
    tell(&mut state, args, |sheet| sheet.plane.format.code())
}

/// `GdipGetImageFlags(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 絵か出力先が NULL なら InvalidParameter、他は読み込んだ絵の値か、画素の並びの値を書いて Ok @test(sake_gdiplus_core::image::calls::tests::an_image_tells_its_plane_and_palette)
pub fn get_image_flags(mut state: State<'_>, args: (GpImage, Va)) -> Result<Answer, Halt> {
    tell(&mut state, args, |sheet| sheet.flags)
}

/// `GdipGetImageType(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 絵か出力先が NULL なら InvalidParameter、他は 1 (ImageTypeBitmap) を書いて Ok @test(sake_gdiplus_core::image::calls::tests::an_image_tells_its_plane_and_palette)
pub fn get_image_type(mut state: State<'_>, args: (GpImage, Va)) -> Result<Answer, Halt> {
    tell(&mut state, args, |_| BITMAP)
}

/// `GdipGetImageDimension(絵, 幅の出力先, 高さの出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 出力先か絵が NULL なら InvalidParameter、他は幅と高さを REAL で書いて Ok @test(sake_gdiplus_core::image::calls::tests::an_image_tells_its_plane_and_palette)
pub fn get_image_dimension(mut state: State<'_>, (image, width, height): (GpImage, Va, Va)) -> Result<Answer, Halt> {
    if width.get() == 0 || height.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let plane = match sheet(state.images, state.sheets, image.0)? {
        Ok(sheet) => sheet.plane,
        Err(status) => return Ok(answer(status)),
    };
    for (out, side) in [(width, plane.width), (height, plane.height)] {
        state.guest.write(out, &whole(side).bits().to_le_bytes())?;
    }
    Ok(answer(Status::Ok))
}

/// `GdipGetImagePalette(絵, 出力先, 大きさ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 出力先か絵が NULL か、大きさが足りないか、色があるのに大きすぎれば InvalidParameter。他はパレット (色が無ければ数 0 だけ) を書いて Ok @test(sake_gdiplus_core::image::calls::tests::an_image_tells_its_plane_and_palette)
pub fn get_image_palette(mut state: State<'_>, (image, out, size): (GpImage, Va, DataLength)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let palette = match sheet(state.images, state.sheets, image.0)? {
        Ok(sheet) => &sheet.palette,
        Err(status) => return Ok(answer(status)),
    };
    let (room, needed) = (host_len(size.0), palette_bytes(palette.colors.len()));
    if room < needed || (room > needed && !palette.colors.is_empty()) {
        return Ok(answer(Status::InvalidParameter));
    }
    let Ok(count) = u32::try_from(palette.colors.len()) else { return Err(Halt::Broken(lost())) };
    let (at, words) = if count == 0 { (out.wrapping_add(4), vec![0]) } else { (out, [palette.flags, count].into_iter().chain(palette.colors.iter().copied()).collect()) };
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    state.guest.write(at, &bytes)?;
    Ok(answer(Status::Ok))
}

/// `GdipGetImagePaletteSize(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 出力先か絵が NULL なら InvalidParameter、他はパレットのバイト数を書いて Ok @test(sake_gdiplus_core::image::calls::tests::an_image_tells_its_plane_and_palette)
pub fn get_image_palette_size(mut state: State<'_>, (image, out): (GpImage, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let size = match sheet(state.images, state.sheets, image.0)? {
        Ok(sheet) => palette_bytes(sheet.palette.colors.len()),
        Err(status) => return Ok(answer(status)),
    };
    let Ok(size) = u32::try_from(size) else { return Err(Halt::Broken(lost())) };
    state.guest.write(out, &size.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipCloneImage(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 絵か出力先が NULL なら InvalidParameter で出力先に触れない。他は同じ画素を分け合う絵のポインタを書いて Ok。貸し出している絵の写しも、同じ貸し出しを分け合う @test(sake_gdiplus_core::image::calls::tests::an_image_tells_its_plane_and_palette)
pub fn clone_image(mut state: State<'_>, (image, out): (GpImage, HandleOut)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let image = match held(state.images, image.0)? {
        Ok(image) => *image,
        Err(status) => return Ok(answer(status)),
    };
    share(state.sheets, image.sheet).map_err(Halt::Broken)?;
    give_to(Shelf { made: state.made, table: state.images }, &mut state.guest, image, out)
}
