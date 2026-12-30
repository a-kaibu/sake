//! 画像の並び (comctl32 の ImageList) の帯: ビットマップを作り、ビットマップか DC へ写し、画素を書き換える。
//!
//! 写す規則は BitBlt と同じ (マスクの白黒は、文字の色が黒、背景の色が白の DC へ写す)。ビットマップどうしは、作ったばかりの DC に
//! 選んだときと同じに写す。

use sake_gdi32_core::measures::{backwards, pixel_count};
use sake_gdi32_core::figures::Pair;
use sake_gdi32_core::dc::Value;
use sake_num::{Absent, OrAbsent};
use sake_raster::geom::{Point, Size};
use sake_save::Save;
use sake_gdi32_core::strip::{Channel, Veil, Window, asked, spread};
use kome::Resource;

use super::super::palette::HALFTONE_ENTRIES;
pub use sake_gdi32_core::strip::{Place, Share};
use super::super::{Dib, Object, Spare};
use super::super::api::{dib_bits, dib_mapped};
use super::*;
use sake_gdi32_core::blt::Source;

/// 転送先と転送元の論理積の ROP3 の番号 (SRCAND)。
const AND: u8 = 0x88;
/// 転送先と転送元の論理和の ROP3 の番号 (SRCPAINT)。
const OR: u8 = 0xEE;
/// 転送元を反転したものとの論理積の ROP3 の番号 (DSna)。
const WITHOUT: u8 = 0x22;
/// 32 ビットの画素の上の 8 ビット。
const TOP: u32 = 0xFF00_0000;

/// ILC_COLOR4 の帯の色表 (guest/imageops.golden の 4 ビットの帯の画素)。
const VGA: [[u8; 3]; 16] = [
    [0, 0, 0], [0x80, 0, 0], [0, 0x80, 0], [0x80, 0x80, 0], [0, 0, 0x80], [0x80, 0, 0x80], [0, 0x80, 0x80], [0xC0, 0xC0, 0xC0],
    [0x80, 0x80, 0x80], [0xFF, 0, 0], [0, 0xFF, 0], [0xFF, 0xFF, 0], [0, 0, 0xFF], [0xFF, 0, 0xFF], [0, 0xFF, 0xFF], [0xFF, 0xFF, 0xFF],
];

/// 帯の画素の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Grain {
    /// 画面と同じ 32 ビットの装置のビットマップ。
    Screen,
    /// 白黒の装置のビットマップ。
    Mono,
    /// DIB セクション (上の行が後)。
    Section(Depth),
}

/// 写す先か写す元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// ビットマップ。
    Bitmap(Hgdi),
    /// DC (その論理座標と clip に従う)。
    Dc(u32),
}

/// 写し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stamp {
    /// そのまま写す。
    Copy,
    /// 転送先との論理積 (マスクの白を残し、黒を消す)。
    And,
    /// 転送先との論理和。
    Or,
    /// 転送元の白い所の色を消す (上の 8 ビットは残る)。
    Without,
}

impl Stamp {
    /// ROP3 の番号。
    ///
    /// # 契約
    /// - 後: 写し方の ROP3 の番号 @test(sake::guests imageops::the_default_host_matches_windows)
    const fn code(self) -> u8 {
        match self {
            Stamp::Copy => SRCCOPY,
            Stamp::And => AND,
            Stamp::Or => OR,
            Stamp::Without => WITHOUT,
        }
    }
}

/// 画素 0 の帯のビットマップを作る。
///
/// # 契約
/// - 拒む: 並びを作れない大きさなら `api` の `Unsupported`。場所やオブジェクトが尽きれば `Limit`
/// - 後: 形 `grain` のビットマップのハンドル (4 ビットの色表は VGA の 16 色、8 ビットは中間調のパレットの 256 色) @test(sake::guests imageops::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 画素のメモリを確保した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Grain, sake_geom::Size<u32>) -> Result<Hgdi, End>)]
pub fn make_strip(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, grain: Grain, size: sake_geom::Size<u32>) -> Result<Hgdi, End> {
    let sake_geom::Size { width, height } = size;
    let bad = unsupported(api, Gdi32Case::DibBadSize);
    let layout = |depth: Depth| Layout::new(Size { width: i32::try_from(width).ok()?, height: i32::try_from(height).ok()? }, depth);
    let bitmap = match grain {
        Grain::Screen | Grain::Mono => {
            layout(Depth::Rgb32).ok_or(bad)?;
            let cells = pixel_count(size);
            let format = if grain == Grain::Mono { Format::Mono } else { Format::Screen };
            Bitmap::Device(super::super::Device { width, height, format, pixels: vec![device::BLACK; cells], spare: Spare::Zero })
        }
        Grain::Section(depth) => {
            let layout = layout(depth).ok_or(bad)?;
            let palette = match depth {
                Depth::Indexed4 => VGA.iter().map(|&[red, green, blue]| Quad { blue, green, red, reserved: 0 }).collect(),
                Depth::Indexed8 => HALFTONE_ENTRIES.iter().map(|entry| {
                    let [red, green, blue, _] = entry.to_le_bytes();
                    Quad { blue, green, red, reserved: 0 }
                }).collect(),
                Depth::Indexed1 | Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => Vec::new(),
            };
            Bitmap::Dib(Dib { bits: dib_bits(ctx, layout)?, mapped: dib_mapped(layout)?.get(), layout, palette })
        }
    };
    ctx.dll_mut().insert(Object::Bitmap(bitmap, None)).ok_or(End::Limit(Resource::Objects))
}

/// ビットマップ `bitmap` を選んだ、作ったばかりのメモリ DC の描く先。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルと既定のビットマップは `api` の `Unsupported`
/// - 後: 属性が作ったときのままで、clip がビットマップの全体の描く先 @test(sake::guests imageops::the_default_host_matches_windows)
fn on_bitmap(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, bitmap: Hgdi) -> Result<Target, End> {
    target_of(ctx, api, ctx.dll().new_dc(Surface::Bitmap(bitmap), None).state())
}

/// ビットマップの幅と高さ。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルと既定のビットマップは `api` の `Unsupported`
/// - 後: 幅と高さ @test(sake::guests imageops::the_default_host_matches_windows)
pub fn strip_size(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, bitmap: Hgdi) -> Result<(u32, u32), End> {
    let layout = on_bitmap(ctx, api, bitmap)?.pixels.layout();
    Ok((layout.width(), layout.height()))
}

/// ビットマップの画素の深さ。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルと既定のビットマップは `api` の `Unsupported`
/// - 後: 画素の深さ @test(sake::guests imagemasked::the_default_host_matches_windows)
pub fn strip_depth(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, bitmap: Hgdi) -> Result<Depth, End> {
    Ok(on_bitmap(ctx, api, bitmap)?.pixels.layout().depth())
}

/// ビットマップの全体を写した画素。
#[derive(Debug, PartialEq, Eq)]
pub struct Copied {
    /// 幅と高さ。
    pub size: (u32, u32),
    /// 上の行からの画素。
    pub pixels: Vec<u32>,
}

/// ビットマップ `source` の全体を、形 `grain` の新しいビットマップへ写した画素 (CreateIconIndirect が面を写すとき)。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルと既定のビットマップ、作れない大きさは `api` の `Unsupported`、読めない画素は `End`
/// - 後: 無いハンドルなら `None`。色は 0xAARRGGBB (上の 8 ビットは 32 ビットの面だけが持つ)、白黒は白の画素だけが 0 でない。DC に選んであるビットマップを白黒へ写すと全て 0 @test(sake::guests iconmade::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 写す先を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, Grain) -> Result<Option<Copied>, End>)]
pub fn copied_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, source: Hgdi, grain: Grain) -> Result<Option<Copied>, End> {
    let Some(object) = ctx.dll().objects.get(&source) else { return Ok(None) };
    let held = matches!(object, Object::Bitmap(_, Some(_)));
    let size = strip_size(ctx, api, source)?;
    let (width, height) = (size.0.cast_signed(), size.1.cast_signed());
    let copy = make_strip(ctx, api, grain, sake_geom::Size { width: size.0, height: size.1 })?;
    if !held || grain != Grain::Mono {
        stamp_strip(ctx, api, Side::Bitmap(copy), Side::Bitmap(source), Place { to: (0, 0), size: (width, height), from: (0, 0) }, Stamp::Copy)?;
    }
    let pixels = strip_pixels(ctx, api, copy, [0, 0, width, height])?.into_iter().flatten().collect();
    super::super::api::delete_object(ctx, (copy,))?;
    Ok(Some(Copied { size, pixels }))
}

/// `source` の一部を `onto` へ写す。
///
/// # 契約
/// - 拒む: 描けない DC とビットマップ、`blit` の拒むものは `End`
/// - 後: 幅か高さが負なら何もしない。他は、転送元の外と clip の外を除いて `stamp` で写す (白黒から色へは、黒が 0、白が 0xFFFFFF) @test(sake::guests imageops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Side, Side, Place, Stamp) -> Result<(), End>)]
pub fn stamp_strip(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, onto: Side, source: Side, place: Place, stamp: Stamp) -> Result<(), End> {
    let Place { to: (x, y), size: (width, height), from: (sx, sy) } = place;
    if width < 0 || height < 0 {
        return Ok(());
    }
    let surface = |ctx: &Ctx<'_, '_, Gdi>, side: Side| match side {
        Side::Bitmap(bitmap) => on_bitmap(ctx, api, bitmap),
        Side::Dc(dc) => draw_target(ctx, api, dc),
    };
    let mut target = surface(ctx, onto)?;
    target.dc.attributes.replace(Value::Text, 0);
    target.dc.attributes.replace(Value::Background, 0x00FF_FFFF);
    let source = surface(ctx, source)?;
    let on = |dc: &DcState, x: i32, y: i32| area(api, dc, x.cast_unsigned(), y.cast_unsigned(), width.cast_unsigned(), height.cast_unsigned());
    let area = on(&target.dc, x, y)?;
    let from = on(&source.dc, sx, sy)?;
    let shift = Pair { to: area, from }.offset();
    let mix = mix_of(ctx.dll(), api, &source, &target)?;
    blit(ctx, api, &target, area, Source { pixels: &source.pixels, mix, shift }, (stamp.code(), &Pattern::Solid(0)))
}

/// 左上と大きさの並びで頼まれた矩形。
fn boxed([left, top, width, height]: [i32; 4]) -> Area {
    asked(Point { x: left, y: top }, sake_geom::Size { width, height })
}

/// ビットマップの矩形の画素を `pixel(x, y, 今の値)` の値にする (値はビットマップの形式の生の値、32 ビットは 0xAARRGGBB)。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルと既定のビットマップ、読み書きできない画素は `End`
/// - 後: ビットマップの中の矩形の画素が新しい値 @test(sake::guests imageops::the_default_host_matches_windows)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdi>, &str, Hgdi, [i32; 4], F) -> Result<(), End>)]
pub fn edit_strip<F: FnMut(u32, u32, u32) -> u32>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, bitmap: Hgdi, area: [i32; 4], mut pixel: F) -> Result<(), End> {
    let target = on_bitmap(ctx, api, bitmap)?;
    for part in target.clip.intersect(boxed(area)).areas() {
        paint(ctx, &target.pixels, *part, |x, y, old| Ok(pixel(x, y, old)))?;
    }
    Ok(())
}

/// ビットマップの矩形の画素の生の値 (32 ビットは 0xAARRGGBB)。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルと既定のビットマップ、読めない画素は `End`
/// - 後: 左上から行の順に幅 × 高さ個。ビットマップの外は `None` @test(sake::guests imageextra::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 画素を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, [i32; 4]) -> Result<Vec<Option<u32>>, End>)]
pub fn strip_pixels(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, bitmap: Hgdi, area: [i32; 4]) -> Result<Vec<Option<u32>>, End> {
    let source = on_bitmap(ctx, api, bitmap)?;
    let asked = boxed(area);
    let within = asked.intersect(source.pixels.layout().bounds());
    let read = if within.is_empty() { Vec::new() } else { source_pixels(ctx, api, &source.pixels, within, (&source.pixels, Mix::Same, Placing::Copied))? };
    spread(Window { asked, within }, read).ok_or(state("ビットマップの画素の数"))
}

/// マスク `mask` の白い画素に当たる `bitmap` の画素を、`color` (上の 8 ビットは 0) にする。二つのビットマップの同じ矩形を使う。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルと既定のビットマップ、読み書きできない画素、色表が空の DIB は `End`
/// - 後: 矩形の中のマスクの白い画素だけが `color` (色表の形式は最も近い番号) @test(sake::guests imageops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, Hgdi, Place, Rgb) -> Result<(), End>)]
pub fn tint_strip(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, bitmap: Hgdi, mask: Hgdi, place: Place, color: Rgb) -> Result<(), End> {
    let target = on_bitmap(ctx, api, bitmap)?;
    let mask = on_bitmap(ctx, api, mask)?;
    let raw = to_raw(color, target.pixels.layout().depth(), target.pixels.palette()).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?;
    let shift = place.shift();
    let within = place.onto().intersect(mask.pixels.layout().bounds().shift(backwards(shift)));
    for part in target.clip.intersect(within).areas() {
        let from = part.shift(shift);
        let mut covers = source_pixels(ctx, api, &mask.pixels, from, (&mask.pixels, Mix::Same, Placing::Copied))?.into_iter();
        paint(ctx, &target.pixels, *part, |_, _, old| Ok(if covers.next().ok_or(state("マスクの画素の数"))? & !TOP == 0 { old } else { raw }))?;
    }
    Ok(())
}

/// ビットマップの形式で `color` がそのままの色になるか。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルと既定のビットマップ、色表が空の DIB は `End`
/// - 後: 形式の値にして戻した色が `color` と同じなら真 @test(sake::guests imageextra::the_default_host_matches_windows)
pub fn holds_color(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, bitmap: Hgdi, color: Rgb) -> Result<bool, End> {
    let pixels = on_bitmap(ctx, api, bitmap)?.pixels;
    let depth = pixels.layout().depth();
    let raw = to_raw(color, depth, pixels.palette()).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?;
    Ok(from_raw(raw, depth, pixels.palette()) == Some(color))
}

/// ビットマップ `bitmap` の一部を `other` (`None` なら写す先に今ある画素) と混ぜて、同じビットマップの別の所へ写す。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルと既定のビットマップ、読み書きできない画素、16 ビット (5・5・5) と 24・32 ビットでない形式は `End`
/// - 後: 上の行から順に、左の画素から順に、写す先の画素が、写す元の画素と相手の色の [`mixed`] (写す先と元が重なれば、書いた後の画素を読む)。写す先か写す元がビットマップの外の画素は変えない @test(sake::guests imageveil::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, Place, Option<Rgb>, Share) -> Result<(), End>)]
pub fn mix_strip(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, bitmap: Hgdi, place: Place, other: Option<Rgb>, share: Share) -> Result<(), End> {
    let layout = on_bitmap(ctx, api, bitmap)?.pixels.layout();
    let channel = match layout.depth() {
        Depth::Rgb555 => Channel::Five,
        Depth::Rgb24 | Depth::Rgb32 => Channel::Eight,
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 | Depth::Rgb565 => return Err(state("混ぜる帯の画素の形")),
    };
    let other = other.and_then(|color| to_raw(color, layout.depth(), &[]));
    let (columns, lines) = (layout.width().min(i32::MAX.cast_unsigned()).cast_signed(), layout.height().min(i32::MAX.cast_unsigned()).cast_signed());
    let mut pixels = strip_pixels(ctx, api, bitmap, [0, 0, columns, lines])?;
    Veil { size: sake_geom::Size { width: columns, height: lines }, place, other, channel, share }.apply(&mut pixels);
    let mut next = pixels.into_iter();
    edit_strip(ctx, api, bitmap, [0, 0, columns, lines], |_, _, old| next.next().flatten().absent(Absent::PastEnd, old))
}
