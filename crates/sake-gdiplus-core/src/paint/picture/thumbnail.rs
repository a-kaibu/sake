//! `GdipGetImageThumbnail`。絵の全体を、不透明度を掛けた 32 ビットの新しい絵へ、外を裏返して拾う双線形で置く (guest/gdipthm.golden)。

use sake_gdiplus_rules::graphics::{Graphics, Target};
use sake_gdiplus_rules::loaded::RawFormat;
use sake_gdiplus_rules::attributes::Attributes;
use sake_gdiplus_rules::paint::wrap::Wrap;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::status::Status;
use sake_geom::Size;
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{GpImage, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_gdiplus_rules::brush::Image;
use sake_gdiplus_rules::pixel::palette::Palette;

use super::{Place, draw_on};
use crate::cases::GdiplusCase;
use crate::image::calls::keyed;
use crate::image::create::owned_size;
use crate::image::leave::lost;
use crate::objects::{Shelf, answer, give, give_nothing, upcoming};
use crate::paint::{Drawn, State};

/// 幅と高さを共に 0 にしたときの大きさ。
const DEFAULT_SIDE: u32 = 120;

/// `WrapModeTileFlipXY`。
const TILE_FLIP_XY: u32 = 3;

/// 確保を待つ縮小版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Making {
    /// 元の絵。
    image: u32,
    /// 確保できたら `scan0` を入れる画素の並び。
    plane: Plane,
    /// 出力先の番地。
    out: u32,
}

type Taken = Result<Step<Allocate, Making>, Halt>;

/// `GdipGetImageThumbnail(絵, 幅, 高さ, 出力先, 中断の関数, その値)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、中断の関数は `ImageCallback`、ファイルから読んだ JPEG と TIFF などの埋め込みの縮小版を持ちうる絵は `ImageSource`、確保できない大きさは `ImageShape`、番号が尽きれば `ObjectsRunOut`、[`draw_on`] の拒む形
/// - 後: 絵か出力先が NULL なら InvalidParameter、貸し出している絵は ObjectBusy。幅と高さの一方だけが 0 なら NULL を書いて OutOfMemory。共に 0 なら 120 × 120。他は縮小した絵を渡して Ok @test(sake::guests gdipthm::the_default_host_matches_windows)
pub struct Thumbnail;

impl Operation for Thumbnail {
    type Args = (GpImage, Number, Number, Va, Va, Va);
    type State<'a> = State<'a>;
    type Ask = Allocate;
    type Next = Making;

    fn start(mut state: State<'_>, (image, width, height, out, callback, _): Self::Args) -> Taken {
        if image.0 == 0 || out.get() == 0 {
            return Ok(Step::Done(answer(Status::InvalidParameter)));
        }
        let sheet = match keyed(state.image.images, state.image.sheets, image.0)? {
            Ok((_, sheet)) => sheet,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        if sheet.loan.is_some() {
            return Ok(Step::Done(answer(sheet.busy)));
        }
        if callback.get() != 0 {
            return Err(Halt::Refused(GdiplusCase::ImageCallback.into()));
        }
        if sheet.source.is_some() && !matches!(sheet.raw, RawFormat::Memory | RawFormat::Bmp | RawFormat::Png | RawFormat::Gif) {
            return Err(Halt::Refused(GdiplusCase::ImageSource.into()));
        }
        let size = match (width.0, height.0) {
            (0, 0) => Size { width: DEFAULT_SIDE, height: DEFAULT_SIDE },
            (0, _) | (_, 0) => return Ok(Step::Done(give_nothing(&mut state.image.guest, Status::OutOfMemory, out)?)),
            (width, height) => Size { width, height },
        };
        let format = PixelFormat::Pargb32;
        let (stride, bytes) = owned_size(format, size).ok_or_else(|| Halt::Refused(GdiplusCase::ImageShape.into()))?;
        let plane = Plane { format, width: size.width, height: size.height, stride, scan0: 0 };
        Ok(Step::Ask(Allocate(vec![bytes]), Making { image: image.0, plane, out: out.get() }))
    }

    fn resume(mut state: State<'_>, next: Making, reply: Option<Vec<u32>>) -> Taken {
        let out = Va::new(next.out);
        let Some(block) = reply.and_then(|blocks| blocks.first().copied()) else {
            give_nothing(&mut state.image.guest, Status::InvalidParameter, out)?;
            return Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, Status::InvalidParameter.code())));
        };
        state.image.pixels.insert(block);
        let plane = Plane { scan0: block, ..next.plane };
        let Some(sheet) = state.image.sheets.add(plane, Palette::of(plane.format), true) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
        let Some((made, _)) = upcoming(*state.image.made) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
        let answered = give(Shelf { made: state.image.made, table: state.image.images }, &mut state.image.guest, Image::of(sheet), out)?;
        let mut wrap = Attributes::default();
        wrap.wrap = Some(Wrap { mode: TILE_FLIP_XY, color: 0 });
        let (width, height) = (Real::from_int(plane.width.cast_signed()), Real::from_int(plane.height.cast_signed()));
        let place = Place { at: (Real::ZERO, Real::ZERO), size: Some((width, height)), part: None, adjust: wrap.for_bitmap(), slant: None, lengths: false };
        match draw_on(&mut state, &Graphics::on(Target::Image(made)), next.image, place)? {
            Drawn::Done(Status::Ok) => Ok(Step::Done(answered)),
            Drawn::Done(status) => Ok(Step::Done(answer(status))),
            Drawn::Split(_) => Err(Halt::Broken(lost())),
        }
    }
}
