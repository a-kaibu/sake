//! 絵の一部を写して新しい絵を作る処理。

use sake_gdiplus_rules::brush::Image;
use sake_gdiplus_rules::pixel::area::{Copied, Duplicate, Wanted, duplicate, rounded, within};
use sake_gdiplus_rules::pixel::convert::Way;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::loaded::RawFormat;
use sake_gdiplus_rules::status::Status;
use sake_geom::Size;
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{Coord, Extent, GpImage, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::{State, keyed};
use crate::image::create::{owned_size, with_block};
use crate::image::leave::{lost, share};
use crate::image::turn::{Side, turn_area};
use crate::objects::{Shelf, answer, give, give_nothing};

/// 確保を待つ写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Cloning {
    /// 写す元の絵。
    image: u32,
    /// 元の左上。
    corner: sake_geom::Point<u32>,
    /// 確保できたら `scan0` を入れる画素の並び。
    plane: Plane,
    /// 写しの `GdipGetImageFlags`。
    flags: u32,
    /// 写しの元の形式。
    raw: RawFormat,
    /// 最後のエラーを 0 にするか。読んだ絵の全体か、番号の色の読んだ絵を直すとき (guest/gdipcba.golden)。
    cleared: bool,
    /// 出力先の番地。
    out: u32,
}

type Taken = Result<Step<Allocate, Cloning>, Halt>;

/// `GdipCloneBitmapArea(x, y, 幅, 高さ, 形式, 絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、貸し出している絵と測っていない組み合わせは `UnmeasuredAreaClone`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 絵か出力先が NULL なら InvalidParameter で出力先に触れない。長方形は 0.5 を足して切り下げる。空か絵からはみ出すか形式が GDI+ に無ければ、NULL を書いて OutOfMemory。他は写しの絵を渡して Ok @test(sake::guests gdipcba::the_default_host_matches_windows)
pub struct CloneArea;

impl Operation for CloneArea {
    type Args = (Real, Real, Real, Real, Number, GpImage, Va);
    type State<'a> = State<'a>;
    type Ask = Allocate;
    type Next = Cloning;

    fn start(state: State<'_>, (x, y, width, height, code, image, out): Self::Args) -> Taken {
        start(state, rounded([x, y, width, height]), (code, image, out))
    }

    fn resume(state: State<'_>, next: Cloning, reply: Option<Vec<u32>>) -> Taken {
        resume(state, next, reply)
    }
}

/// `GdipCloneBitmapAreaI(x, y, 幅, 高さ, 形式, 絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`CloneArea`] の拒むもの
/// - 後: [`CloneArea`] と同じで、長方形は整数のまま @test(sake::guests gdipcba::the_default_host_matches_windows)
pub struct CloneAreaI;

impl Operation for CloneAreaI {
    type Args = (Coord, Coord, Extent, Extent, Number, GpImage, Va);
    type State<'a> = State<'a>;
    type Ask = Allocate;
    type Next = Cloning;

    fn start(state: State<'_>, (x, y, width, height, code, image, out): Self::Args) -> Taken {
        start(state, Some(Wanted { x: x.0, y: y.0, width: width.0, height: height.0 }), (code, image, out))
    }

    fn resume(state: State<'_>, next: Cloning, reply: Option<Vec<u32>>) -> Taken {
        resume(state, next, reply)
    }
}

fn unmeasured() -> Halt {
    Halt::Refused(GdiplusCase::UnmeasuredAreaClone.into())
}

/// 長方形 `area` を確かめ、画素を分け合うか、新しい画素の確保を頼む。
fn start(mut state: State<'_>, area: Option<Wanted>, (code, image, out): (Number, GpImage, Va)) -> Taken {
    if out.get() == 0 {
        return Ok(Step::Done(answer(Status::InvalidParameter)));
    }
    let (key, sheet) = match keyed(state.images, state.sheets, image.0)? {
        Ok(found) => found,
        Err(status) => return Ok(Step::Done(answer(status))),
    };
    if sheet.loan.is_some() {
        return Err(unmeasured());
    }
    let from = sheet.plane;
    let size = from;
    let format = if code.0 == 0 { Some(from.format) } else { PixelFormat::of(code.0) };
    let inside = area.and_then(|area| within(Size { width: size.width, height: size.height }, area));
    let (Some(to), Some([x, y, width, height])) = (format.filter(|to| from.format.converts_to(*to)), inside) else {
        return Ok(Step::Done(give_nothing(&mut state.guest, Status::OutOfMemory, out)?));
    };
    let source = Copied { from: from.format, to, flags: sheet.flags, raw: sheet.raw, loaded: sheet.source.is_some(), written: sheet.written, whole: [x, y, width, height] == [0, 0, from.width, from.height] };
    match duplicate(source).ok_or_else(unmeasured)? {
        Duplicate::Shared => {
            share(state.sheets, key).map_err(Halt::Broken)?;
            let Some(held) = state.images.get(&image.0).copied() else { return Err(Halt::Broken(lost())) };
            Ok(Step::Done(give(Shelf { made: state.made, table: state.images }, &mut state.guest, held, out)?))
        }
        Duplicate::Turned { flags, raw } => {
            let Some((stride, bytes)) = owned_size(to, Size { width, height }) else {
                return Ok(Step::Done(give_nothing(&mut state.guest, Status::OutOfMemory, out)?));
            };
            let plane = Plane { format: to, width, height, stride, scan0: 0 };
            Ok(Step::Ask(Allocate(vec![bytes]), Cloning { image: image.0, corner: sake_geom::Point { x, y }, plane, flags, raw, cleared: source.loaded && (source.whole || source.from.indexed()), out: out.get() }))
        }
    }
}

/// 確保した画素へ直して写し、絵を渡す。
fn resume(state: State<'_>, next: Cloning, reply: Option<Vec<u32>>) -> Taken {
    let out = Va::new(next.out);
    with_block(state, (reply, out), |mut state, block| {
        let (_, sheet) = match keyed(state.images, state.sheets, next.image)? {
            Ok(found) => found,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        let from = Side { plane: sheet.plane, corner: next.corner, palette: sheet.palette.clone() };
        let resolution = sheet.resolution;
        let plane = Plane { scan0: block, ..next.plane };
        let to = Side { plane, corner: sake_geom::Point { x: 0, y: 0 }, palette: Palette::of(plane.format) };
        if !turn_area(&mut state.guest, Way::Read, (&from, &to), Size { width: plane.width, height: plane.height })? {
            return Err(Halt::Broken(lost()));
        }
        let Some(made) = state.sheets.add(plane, to.palette, true) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
        if let Some(sheet) = state.sheets.held.get_mut(&made) {
            (sheet.resolution, sheet.flags, sheet.raw) = (resolution, next.flags, next.raw);
        }
        let Some(held) = state.images.get(&next.image).copied() else { return Err(Halt::Broken(lost())) };
        let mut answered = give(Shelf { made: state.made, table: state.images }, &mut state.guest, Image { sheet: made, ..held }, out)?;
        if next.cleared {
            answered.error = Some(WinError::SUCCESS);
        }
        Ok(Step::Done(answered))
    })
}
