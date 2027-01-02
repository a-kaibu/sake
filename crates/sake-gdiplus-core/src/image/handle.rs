//! 絵から作る GDI のビットマップ。

use sake_geom::Point;
use sake_gdi32_core::cases::Gdi32Case;
use sake_gdi32_core::dibsection::calls::Table;
use sake_gdi32_core::state::Dib;
use sake_gdi32_core::surface::{Depth, Layout};
use sake_gdiplus_rules::pixel::convert::Way;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::over::{Background, Over};
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::status::Status;
use kome::Resource;
use sake_geom::Size;
use sake_save::Save;
use sake_winapi::alloc::{DibPages, Mapping};
use sake_winapi::args::{Color, GpImage};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, Operation, Step};

use crate::image::calls::State;
use crate::image::leave::lost;
use crate::image::turn::{Side, reads_as, turn_area};
use crate::objects::{answer, held, refused};
use crate::paint::Placed as _;

/// `GdipCreateHBITMAPFromBitmap` の借りる状態。
pub struct Handles<'a> {
    /// 絵と画素とゲストのメモリ。
    pub image: State<'a>,
    /// GDI の DIB の表。
    pub table: &'a mut dyn Table,
}

/// 画素のメモリを確保した後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    plane: Plane,
    palette: Palette,
    layout: Layout,
    out: Va,
    background: u32,
}

/// `plane` の、不透明度を掛けた 32 ビットの色の画素を全て、背景の色 `background` に重ねる。
fn lay_over(guest: &mut Guest<'_>, plane: &Plane, background: u32) -> Result<(), Halt> {
    let under = Background(background.to_le_bytes());
    let mut row = vec![0; plane.span(plane.width)];
    for y in 0..plane.height {
        let (at, _) = plane.place(Point { x: 0, y });
        guest.read_into(at, &mut row)?;
        for pixel in row.as_chunks_mut::<4>().0 {
            *pixel = Over(*pixel).onto(under);
        }
        guest.write(at, &row)?;
    }
    Ok(())
}

/// `GdipCreateHBITMAPFromBitmap(絵, HBITMAP の出力先, 背景の色)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、DIB の並びを作れない大きさは `DibBadSize`、[`turn_area`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、絵か出力先が NULL か、不透明度を掛けた 32 ビットの色に変換できない並びなら InvalidParameter で出力先に触れない。他は、背景に重ねた画素を下の行から並べた 32 ビットの DIB のハンドルを書いて Ok。絵は貸し出していてもよい @test(sake::guests gdiphbm::the_default_host_matches_windows)
pub struct CreateBitmapHandle;

impl Operation for CreateBitmapHandle {
    type Args = (GpImage, Va, Color);
    type State<'a> = Handles<'a>;
    type Ask = DibPages;
    type Next = Copying;

    fn start(state: Handles<'_>, (image, out, background): Self::Args) -> Result<Step<DibPages, Copying>, Halt> {
        let Handles { image: state, table: _ } = state;
        if let Some(status) = refused(state.running, &[out]) {
            return Ok(Step::Done(answer(status)));
        }
        let key = match held(state.images, image.0)? {
            Ok(image) => image.sheet,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        let Some(sheet) = state.sheets.held.get(&key) else { return Err(Halt::Broken(lost())) };
        let (plane, palette) = (sheet.plane, sheet.palette.clone());
        if !reads_as(PixelFormat::Pargb32, (plane.format, &palette)) {
            return Ok(Step::Done(answer(Status::InvalidParameter)));
        }
        let size = Size { width: plane.width.cast_signed(), height: plane.height.cast_signed() };
        let layout = Layout::new(size, Depth::Rgb32).ok_or_else(|| Halt::Refused(Gdi32Case::DibBadSize.into()))?;
        Ok(Step::Ask(DibPages(layout.bytes()), Copying { plane, palette, layout, out, background: background.0 }))
    }

    fn resume(state: Handles<'_>, next: Copying, mapping: Mapping) -> Result<Step<DibPages, Copying>, Halt> {
        let Handles { image: mut state, table } = state;
        let Copying { plane, palette, layout, out, background } = next;
        let dib = Dib { bits: mapping.base, mapped: mapping.len, layout, palette: Vec::new() };
        let handle = table.insert_dib(dib).ok_or(Halt::Exhausted(Resource::Objects))?;
        let copy = Plane::upended(Size { width: plane.width, height: plane.height }, mapping.base.get());
        let sides = (&Side { plane, corner: Point { x: 0, y: 0 }, palette }, &Side { plane: copy, corner: Point { x: 0, y: 0 }, palette: Palette::default() });
        turn_area(&mut state.guest, Way::Read, sides, Size { width: plane.width, height: plane.height })?;
        lay_over(&mut state.guest, &copy, background)?;
        state.guest.write(out, &handle.0.to_le_bytes())?;
        Ok(Step::Done(answer(Status::Ok)))
    }
}
