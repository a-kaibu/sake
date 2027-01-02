//! 帯のビットマップを作って描く頼みの運び方。何をどの順で描くかは [`sake_comctl32_core::imagelist`] が決める。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::imagelist::ink::{Bitmap, Cmd, Colors, Glyph, Request, Shape, Survey, Target, Told, speckle};
use sake_comctl32_core::imagelist::loading::{Export, Loaded, Loader};
use sake_comctl32_core::layout::frame;
use sake_comctl32_core::pixels::{Cell, Hidden};
use sake_gdi32::Hgdi;
use sake_gdi32::draw::{Place, Side, Stamp};
use sake_save::Save;
use sake_user32::cursor::Hcursor;
use sake_user32::iconinfo::Planes;
use sake_user32::iconmake::{Faces, Plane};

use crate::{Comctl32, needs};

/// 選んだ項目の背景の色の番号 (COLOR_HIGHLIGHT)。
const HIGHLIGHT: u8 = 13;

/// 手順の中で作ったビットマップ。
struct Made(Vec<Hgdi>);

impl Made {
    /// `bitmap` の指すハンドル。
    fn of(&self, bitmap: Bitmap) -> Result<Hgdi, End> {
        match bitmap {
            Bitmap::Held(handle) => Ok(handle),
            Bitmap::Made(at) => self.0.get(at).copied().ok_or_else(|| state("手順で作ったビットマップ")),
        }
    }

    /// 写す先か写す元。
    fn side(&self, target: Target) -> Result<Side, End> {
        Ok(match target {
            Target::Bitmap(bitmap) => Side::Bitmap(self.of(bitmap)?),
            Target::Dc(dc) => Side::Dc(dc),
        })
    }
}

/// 手順を一つ行う。
fn step(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, made: &mut Made, command: Cmd) -> Result<(), End> {
    match command {
        Cmd::Make { grain, size } => made.0.push(needs::make_strip(ctx, api, grain, size)?),
        Cmd::Color { size, pixels } => made.0.push(needs::color_bitmap(ctx, size.width, size.height, pixels)?),
        Cmd::Monochrome { size, colors } => made.0.push(needs::mask_bitmap(ctx, size.width, size.height, sake_gdi32::packed::Pixels { colors, spare: None })?),
        Cmd::Stamp { onto, source, place, stamp } => needs::stamp_strip(ctx, api, made.side(onto)?, made.side(source)?, place, stamp)?,
        Cmd::CopyAll { onto, source } => {
            let (onto, source) = (made.of(onto)?, made.of(source)?);
            let sake_geom::Size { width, height } = needs::strip_size(ctx, api, source)?;
            let (_, size) = frame(0, [width, height]);
            needs::stamp_strip(ctx, api, Side::Bitmap(onto), Side::Bitmap(source), Place { to: sake_geom::Point { x: 0, y: 0 }, size, from: sake_geom::Point { x: 0, y: 0 } }, Stamp::Copy)?;
        }
        Cmd::Tint { bitmap, mask, place, color } => needs::tint_strip(ctx, api, made.of(bitmap)?, made.of(mask)?, place, color)?,
        Cmd::Edit { bitmap, area, edit } => needs::edit_strip(ctx, api, made.of(bitmap)?, area, |x, y, old| edit.pixel(Cell { x, y }, old))?,
        Cmd::Key { image, mask, key, size } => {
            let (image, mask) = (made.of(image)?, made.of(mask)?);
            let area = [0, 0, size.width.cast_signed(), size.height.cast_signed()];
            let pixels = needs::strip_pixels(ctx, api, image, area)?;
            let hidden = Hidden::new(size.width, &pixels, key).ok_or_else(|| state("左上の画素"))?;
            needs::edit_strip(ctx, api, mask, area, |x, y, old| if hidden.at(Cell { x, y }) { sake_comctl32_core::imagelist::ink::WHITE } else { old })?;
            needs::edit_strip(ctx, api, image, area, |x, y, old| if hidden.at(Cell { x, y }) { 0 } else { old })?;
        }
        Cmd::Mix { bitmap, place, other, share } => needs::mix_strip(ctx, api, made.of(bitmap)?, place, other, share)?,
        Cmd::Speckle { into, image, mask, area, color } => {
            let into = made.of(into)?;
            let image = needs::strip_pixels(ctx, api, made.of(image)?, area)?;
            let mask = match mask {
                Some(mask) => needs::strip_pixels(ctx, api, made.of(mask)?, area)?,
                None => Vec::new(),
            };
            let (mut pixels, mut masks) = (image.into_iter(), mask.into_iter());
            needs::edit_strip(ctx, api, into, [0, 0, area[2], area[3]], |x, y, _| speckle(Cell { x, y }, pixels.next().flatten(), masks.next().flatten(), color))?;
        }
        Cmd::Delete(bitmap) => needs::delete_bitmap(ctx, made.of(bitmap)?)?,
    }
    Ok(())
}

/// アイコンの面の写しを core の形にする。
fn glyph(planes: Planes) -> Glyph {
    let colors = match planes.colors {
        sake_user32::iconinfo::Colors::None => Colors::None,
        sake_user32::iconinfo::Colors::Drawn(pixels) => Colors::Drawn(pixels),
        sake_user32::iconinfo::Colors::Artwork => Colors::Artwork,
    };
    Glyph { size: planes.size, mask: planes.mask, colors }
}

/// 頼みに応える。
///
/// # 契約
/// - 拒む: 読めないビットマップ、描けない DC、像を読んでいないアイコンは `End`
/// - 後: 頼みの答え @test(sake::guests imageops::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 手順の途中の失敗
pub(super) fn perform(ctx: &mut Ctx<'_, '_, Comctl32>, request: Request) -> Result<Told, End> {
    Ok(match request {
        Request::Run { api, commands } => {
            let mut made = Made(Vec::new());
            for command in commands {
                step(ctx, api, &mut made, command)?;
            }
            Told::Ran(made.0)
        }
        Request::Faces { api, commands, size, color, mask } => {
            let mut made = Made(Vec::new());
            for command in commands {
                step(ctx, api, &mut made, command)?;
            }
            let area = [0, 0, size.width.cast_signed(), size.height.cast_signed()];
            let plane = |ctx: &mut Ctx<'_, '_, Comctl32>, bitmap| -> Result<Plane, End> {
                let pixels = needs::strip_pixels(ctx, api, made.of(bitmap)?, area)?;
                Ok(Plane { width: size.width, height: size.height, pixels: pixels.into_iter().map(|pixel| pixel.ok_or_else(|| state("面の画素"))).collect::<Result<_, End>>()? })
            };
            let faces = Faces { mask: plane(ctx, mask)?, color: plane(ctx, color)? };
            let icon = needs::icon_of_faces(ctx, faces).ok_or(End::Limit(kome::Resource::Objects))?;
            for handle in made.0 {
                needs::delete_bitmap(ctx, handle)?;
            }
            Told::Made(icon)
        }
        Request::Probe { api, bitmap } => {
            let depth = needs::strip_depth(ctx, api, bitmap)?;
            Told::Shape(Shape { size: needs::strip_size(ctx, api, bitmap)?, depth })
        }
        Request::Survey { api, image, mask, color } => {
            let size = needs::strip_size(ctx, api, image)?;
            let masked = match mask {
                Some(mask) => needs::strip_size(ctx, api, mask)?,
                None => size,
            };
            Told::Surveyed(Survey { image: size, mask: masked, holds: needs::holds_color(ctx, api, image, color)?, highlight: needs::system_color(HIGHLIGHT) })
        }
        Request::Insert(list) => Told::Handle(ctx.dll_mut().insert_list(list).ok_or(End::Limit(kome::Resource::Objects))?),
        Request::Pixels { api, bitmap, area } => Told::Pixels(needs::strip_pixels(ctx, api, bitmap, area)?),
        Request::Icon { api, icon } => Told::Icon(needs::icon_planes(ctx, api, Hcursor(icon))?.map(glyph)),
    })
}

/// 呼ぶ関数のある DLL と名前。
const fn named(export: Export) -> (sake::win::api::Dll, &'static str) {
    use sake::win::api::Dll;
    match export {
        Export::Find { wide: true } => (Dll::Kernel32, "FindResourceW"),
        Export::Find { wide: false } => (Dll::Kernel32, "FindResourceA"),
        Export::Resource => (Dll::Kernel32, "LoadResource"),
        Export::Lock => (Dll::Kernel32, "LockResource"),
        Export::Bitmap { wide: true } => (Dll::User32, "LoadBitmapW"),
        Export::Bitmap { wide: false } => (Dll::User32, "LoadBitmapA"),
    }
}

impl Carry<Comctl32> for Loader {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Loaded, N>, End> {
        Ok(match self {
            Self::Call { export, args } => needs::call(ctx, named(export), args, keep)?,
            Self::Ink(request) => Carried::Now(Loaded::Ink(perform(ctx, request)?), keep),
        })
    }

    fn received(arrived: Arrived<'_>) -> Result<Loaded, End> {
        Ok(Loaded::Value(needs::invoked(arrived)?.value))
    }
}

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        Ok(Carried::Now(perform(ctx, self)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Told, End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}
