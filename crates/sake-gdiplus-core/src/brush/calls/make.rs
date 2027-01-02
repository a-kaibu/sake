//! 絵の筆を作る 5 個の関数。筆は、不透明度を掛けた 32 ビットの色に直した絵の写しを持つ。写しを確保できないときの他は、どの関数も
//! 最後のエラーを変えない (guest/gdiptex.golden)。

use sake_gdiplus_rules::attributes::Adjust;
use sake_gdiplus_rules::brush::{Brush, Image, Texture};
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::pixel::convert::Way;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::status::Status;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{Coord, EnumNumber, Extent, GpAttributes, GpImage};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::brush::calls::sharing::State;
use crate::cases::GdiplusCase;
use crate::image::calls::keyed;
use crate::image::create::owned_size;
use crate::image::leave::lost;
use crate::image::lock::inside;
use crate::image::sheets::Sheets;
use crate::image::sole::place;
use crate::image::turn::{Side, reads_as, turn_area};
use crate::objects::{Shelf, answer, give, give_nothing, held, refused};

/// 塗り方の番号の最小 (WrapModeTile)。
const TILE: u32 = 0;
/// 塗り方の番号の最大 (WrapModeClamp)。
const CLAMP: u32 = 4;

/// 確保を待つ筆。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Cutting {
    /// 元の画素の番号。
    from: u32,
    /// 長方形の左上。
    corner: sake_geom::Point<u32>,
    /// 長方形の幅と高さを持つ、確保できたら `scan0` を入れる写しの並び。
    plane: Plane,
    /// 塗り方。
    wrap: u32,
    /// 絵の属性を通すときの、写しの色の直し方。
    recolor: Option<Adjust>,
    /// 写しの `GdipGetImageFlags` の答え。
    flags: u32,
    /// 作れたら最後のエラーを 0 にするか。読んだ絵の画素を不透明度を掛けた色で写すと Windows はそうする (guest/gdiptxia.golden の loaded)。
    clears: bool,
    /// 出力先の番地。
    out: u32,
}

/// 作る筆の、絵と長方形 (無ければ全体) と塗り方と出力先。
#[derive(Clone, Copy, Debug)]
struct Order {
    image: u32,
    area: Option<[u32; 4]>,
    wrap: u32,
    attributes: u32,
    out: Va,
}

/// 絵の長方形を写す先の画素の確保を頼む。
fn cut(mut state: State<'_>, Order { image, area, wrap, attributes, out }: Order) -> Result<Step<Allocate, Cutting>, Halt> {
    if let Some(status) = refused(state.running, &[out]) {
        return Ok(Step::Done(answer(status)));
    }
    if image == 0 {
        return Ok(Step::Done(answer(Status::InvalidParameter)));
    }
    if wrap > CLAMP {
        return Ok(Step::Done(give_nothing(&mut state.guest, Status::OutOfMemory, out)?));
    }
    let (key, sheet) = match keyed(state.images, state.sheets, image)? {
        Ok(found) => found,
        Err(status) => return Ok(Step::Done(answer(status))),
    };
    let (from, loaded, flags) = (sheet.plane, sheet.source.is_some(), sheet.flags);
    let through = if attributes == 0 {
        None
    } else {
        let found = match held(state.attributes, attributes)? {
            Ok(found) => found,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        Some(found.textured().ok_or(Halt::Refused(GdiplusCase::TextureAttributes.into()))?)
    };
    let converted = through.is_some_and(|through| through.converted);
    // 読んだ絵の番号の色を直した写しは測っていない。
    if converted && loaded && from.format.indexed() {
        return Err(Halt::Refused(GdiplusCase::TextureAttributes.into()));
    }
    let (format, flags) = match converted {
        false => (PixelFormat::Pargb32, flags),
        true if from.format.indexed() => (from.format, flags),
        // 読んだ絵の色を直した写しは、読んだ絵の旗を持たない (guest/gdiptxia.golden の loaded)。
        true => (PixelFormat::Argb32, if loaded { PixelFormat::Argb32.image_flags() } else { flags }),
    };
    let wrap = through.map(|through| through.wrap).absent(Absent::Omitted, wrap);
    let recolor = through.and_then(|through| through.adjust).filter(|_| converted);
    let rectangle = area.absent(Absent::Omitted, [0, 0, from.width, from.height]);
    let target = inside(&from, rectangle).and_then(|(loan, width)| {
        owned_size(format, sake_geom::Size { width, height: loan.height }).map(|(stride, bytes)| (loan, width, stride, bytes))
    });
    let Some((loan, width, stride, bytes)) = target.filter(|_| reads_as(format, (from.format, &sheet.palette))) else {
        return Ok(Step::Done(give_nothing(&mut state.guest, Status::OutOfMemory, out)?));
    };
    readable(&mut state, &from, (loan.x, loan.y), (width, loan.height))?;
    let plane = Plane { format, width, height: loan.height, stride, scan0: 0 };
    Ok(Step::Ask(Allocate(vec![bytes]), Cutting { from: key, corner: sake_geom::Point { x: loan.x, y: loan.y }, plane, wrap, recolor, flags, clears: loaded && !converted, out: out.get() }))
}

/// 写す画素の行が全て読めることを、確保を頼む前に確かめる。
fn readable(state: &mut State<'_>, plane: &Plane, (x, y): (u32, u32), (width, height): (u32, u32)) -> Result<(), Halt> {
    let span = plane.span(width);
    for line in 0..height {
        state.guest.read_vec(place(plane, x, y.wrapping_add(line)), span)?;
    }
    Ok(())
}

/// 確保した画素へ写し、筆を作る。
fn finish(mut state: State<'_>, next: Cutting, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Cutting>, Halt> {
    let out = Va::new(next.out);
    let Some(block) = reply.and_then(|blocks| blocks.first().copied()) else {
        give_nothing(&mut state.guest, Status::OutOfMemory, out)?;
        return Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, Status::OutOfMemory.code())));
    };
    state.pixels.insert(block);
    let plane = Plane { scan0: block, ..next.plane };
    let image = copy(&mut state.guest, state.sheets, (next.from, next.corner, plane), next.recolor)?;
    if let Some(sheet) = state.sheets.held.get_mut(&image.sheet) {
        sheet.flags = next.flags;
    }
    let brush = Brush::Texture(Texture { image, wrap: next.wrap, matrix: Matrix::IDENTITY });
    let mut given = give(Shelf { made: state.made, table: state.brushes }, &mut state.guest, brush, out)?;
    if next.clears {
        given.error = Some(WinError::SUCCESS);
    }
    Ok(Step::Done(given))
}

/// 画素の番号 `from` の `corner` からの長方形を、新しい画素 `plane` へ写した絵。
fn copy(guest: &mut sake_winapi::guest::Guest<'_>, sheets: &mut Sheets, (from, corner, plane): (u32, sake_geom::Point<u32>, Plane), recolor: Option<Adjust>) -> Result<Image, Halt> {
    let Some(sheet) = sheets.held.get(&from) else { return Err(Halt::Broken(lost())) };
    let source = Side { plane: sheet.plane, corner, palette: sheet.palette.clone() };
    // 番号の絵は番号のまま写し、色はパレットで直す。
    let palette = if plane.format.indexed() { recolored(&source.palette, recolor) } else { Palette::default() };
    let Some(key) = sheets.add(plane, palette.clone(), true) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
    let target = Side { plane, corner: sake_geom::Point { x: 0, y: 0 }, palette };
    turn_area(guest, Way::Read, (&source, &target), sake_geom::Size { width: plane.width, height: plane.height })?;
    if let Some(recolor) = recolor.filter(|_| !plane.format.indexed()) {
        for line in 0..plane.height {
            let address = place(&plane, 0, line);
            let mut row = guest.read_vec(address, plane.span(plane.width))?;
            for pixel in row.as_chunks_mut::<4>().0 {
                *pixel = recolor.apply(u32::from_le_bytes(*pixel)).to_le_bytes();
            }
            guest.write(address, &row)?;
        }
    }
    Ok(Image::of(key))
}

/// パレット `palette` の色を `recolor` で直したもの。
fn recolored(palette: &Palette, recolor: Option<Adjust>) -> Palette {
    let mut held = palette.clone();
    if let Some(recolor) = recolor {
        for color in &mut held.colors {
            *color = recolor.apply(*color);
        }
    }
    held
}

/// 引数を [`Order`] にする [`Operation`] の型を作る。
macro_rules! makers {
    ($($(#[$doc:meta])* $name:ident($($kind:ty),+) = $order:expr;)+) => {
        $($(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = ($($kind,)+);
            type State<'a> = State<'a>;
            type Ask = Allocate;
            type Next = Cutting;

            fn start(state: State<'_>, args: Self::Args) -> Result<Step<Allocate, Cutting>, Halt> {
                let order: fn(Self::Args) -> Result<Order, Halt> = $order;
                cut(state, order(args)?)
            }

            fn resume(state: State<'_>, next: Cutting, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Cutting>, Halt> {
                finish(state, next, reply)
            }
        })+
    };
}

/// [`Real::to_int`] で整数に丸めた長方形。
fn rounded(values: [Real; 4]) -> Option<[u32; 4]> {
    Some(values.map(Real::to_int))
}

/// 整数の長方形。
fn integers((x, y, width, height): (Coord, Coord, Extent, Extent)) -> Option<[u32; 4]> {
    Some([x.0, y.0, width.0, height.0].map(i32::cast_unsigned))
}

makers! {
    /// `GdipCreateTexture(絵, 塗り方, 出力先)`。
    ///
    /// # 契約
    /// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`、触れられなければ access violation
    /// - 後: 起きていなければ GdiplusNotInitialized、絵か出力先が NULL なら InvalidParameter で出力先に触れない。塗り方が 4 より大きいか、絵の並びが変換できないか、写しを確保できなければ NULL を書いて OutOfMemory (確保できないときの最後のエラーは ERROR_NOT_ENOUGH_MEMORY)、他は絵の全体の筆のポインタを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::make::a_texture_brush_is_cut_from_an_image)
    CreateTexture(GpImage, EnumNumber, Va) = |(image, wrap, out)| Ok(Order { image: image.0, area: None, wrap: wrap.0, attributes: 0, out });

    /// `GdipCreateTexture2(絵, 塗り方, 左, 上, 幅, 高さ, 出力先)`。
    ///
    /// # 契約
    /// - 後: [`CreateTexture`] と同じで、どの値も [`Real::to_int`] で整数に丸めた長方形の筆。長方形が空か絵の外に出れば OutOfMemory @test(sake_gdiplus_core::brush::calls::tests::make::a_texture_brush_is_cut_from_an_image)
    CreateTexturePart(GpImage, EnumNumber, Real, Real, Real, Real, Va) = |(image, wrap, x, y, width, height, out)| {
        Ok(Order { image: image.0, area: rounded([x, y, width, height]), wrap: wrap.0, attributes: 0, out })
    };

    /// `GdipCreateTexture2I(絵, 塗り方, 左, 上, 幅, 高さ, 出力先)`。
    ///
    /// # 契約
    /// - 後: [`CreateTexture`] と同じで、長方形の筆。長方形が空か絵の外に出れば OutOfMemory @test(sake_gdiplus_core::brush::calls::tests::make::a_texture_brush_is_cut_from_an_image)
    CreateTexturePartI(GpImage, EnumNumber, Coord, Coord, Extent, Extent, Va) = |(image, wrap, x, y, width, height, out)| {
        Ok(Order { image: image.0, area: integers((x, y, width, height)), wrap: wrap.0, attributes: 0, out })
    };

    /// `GdipCreateTextureIA(絵, 絵の属性, 左, 上, 幅, 高さ, 出力先)`。
    ///
    /// # 契約
    /// - 拒む: 知らないポインタは `UnknownObject`、塗り方が 4 より大きい属性と、色の指定がある属性と読んだ番号の絵は `TextureAttributes`
    /// - 後: 属性が NULL なら塗り方が 0 (WrapModeTile) の [`CreateTexturePart`] の答え。他は塗り方が属性の指定 (無ければ 4) で、色の指定があれば写しは不透明度を掛けない色か番号で、絵の指定 (無ければ既定) で色を直す @test(sake::guests gdiptxia::the_default_host_matches_windows)
    CreateTextureIa(GpImage, GpAttributes, Real, Real, Real, Real, Va) = |(image, attributes, x, y, width, height, out)| {
        Ok(Order { image: image.0, area: rounded([x, y, width, height]), wrap: TILE, attributes: attributes.0, out })
    };

    /// `GdipCreateTextureIAI(絵, 絵の属性, 左, 上, 幅, 高さ, 出力先)`。
    ///
    /// # 契約
    /// - 後: [`CreateTextureIa`] と同じで、整数の長方形 @test(sake::guests gdiptxia::the_default_host_matches_windows)
    CreateTextureIaI(GpImage, GpAttributes, Coord, Coord, Extent, Extent, Va) = |(image, attributes, x, y, width, height, out)| {
        Ok(Order { image: image.0, area: integers((x, y, width, height)), wrap: TILE, attributes: attributes.0, out })
    };
}
