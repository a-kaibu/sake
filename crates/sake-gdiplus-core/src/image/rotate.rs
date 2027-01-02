//! 絵の回転と反転 (GdipImageRotateFlip)。新しい画素を確保して回した画素を書き、絵をそこへ移す。呼び元の画素は変えず、写しと分け合っていた
//! 画素は写しに残る (guest/gdiprf.golden)。

use sake_geom::{Point, Size};
use sake_gdiplus_rules::graphics::{Graphics, Target};
use sake_gdiplus_rules::loaded::{RawFormat, Resolution};
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::pixel::rotate::{Column, Turn, copy_pixel};
use sake_gdiplus_rules::status::Status;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{EnumNumber, GpImage};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::{State, keyed};
use crate::image::create::{MOST_SIDE, owned_size};
use crate::image::leave::{Discard, lost};
use crate::image::sheets::OnTurn;
use crate::image::sole::{Animated, adopt, place, take};
use crate::objects::answer;

/// 確保を待つ回した画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Turning {
    /// 絵のポインタ。
    image: u32,
    /// 回転と反転の種類。
    kind: u32,
    /// 確保できたら `scan0` を入れる画素の並び。
    plane: Plane,
}

/// 画素の確保と、無くなった画素の後始末の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need {
    /// 画素を確保する。
    Pixels(Allocate),
    /// 後始末をする。
    Discard(Discard),
}

/// 頼みの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Turned {
    /// 確保を待つ。
    Pixels(Turning),
    /// 後始末を待つ。
    Discarded(bool),
}

impl sake_winapi::step::Ask for Need {
    type Reply = Option<Vec<u32>>;
}

/// `GdipImageRotateFlip(絵, 種類)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、画素を貸し出しているか描く先のある絵は `RotatedInUse`、幅か高さが [`MOST_SIDE`] を超えれば
///   `HugeImage`、画素に触れられなければ access violation
/// - 後: 絵が NULL か種類が 8 以上なら InvalidParameter。種類 0 は何も変えずに Ok。他は画素の確保を頼み、確保できなければ最後のエラーが
///   ERROR_NOT_ENOUGH_MEMORY の GenericError。できれば回した画素へ絵を移して Ok。幅と高さが入れ替わる種類は解像度も入れ替わる
///   @test(sake::guests gdiprf::the_default_host_matches_windows)
pub struct RotateFlip;

impl Operation for RotateFlip {
    type Args = (GpImage, EnumNumber);
    type State<'a> = State<'a>;
    type Ask = Need;
    type Next = Turned;

    fn start(state: State<'_>, (image, kind): Self::Args) -> Result<Step<Need, Turned>, Halt> {
        let Some(turn) = Turn::of(kind.0) else { return Ok(Step::Done(answer(Status::InvalidParameter))) };
        let sheet = match keyed(state.images, state.sheets, image.0)? {
            Ok((_, sheet)) => sheet,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        if turn.keeps() {
            return Ok(Step::Done(answer(Status::Ok)));
        }
        let drawn = state.graphics.values().any(|graphics: &Graphics| graphics.target == Target::Image(image.0));
        if sheet.loan.is_some() || drawn {
            return Err(Halt::Refused(GdiplusCase::RotatedInUse.into()));
        }
        let from = sheet.plane;
        if from.width > MOST_SIDE || from.height > MOST_SIDE {
            return Err(Halt::Refused(GdiplusCase::HugeImage.into()));
        }
        let Size { width, height } = turn.size(Size { width: from.width, height: from.height });
        let Some((stride, bytes)) = owned_size(from.format, Size { width, height }) else { return Ok(Step::Done(answer(Status::GenericError))) };
        let plane = Plane { format: from.format, width, height, stride, scan0: 0 };
        Ok(Step::Ask(Need::Pixels(Allocate(vec![bytes])), Turned::Pixels(Turning { image: image.0, kind: kind.0, plane })))
    }

    fn resume(state: State<'_>, next: Turned, reply: Option<Vec<u32>>) -> Result<Step<Need, Turned>, Halt> {
        match next {
            Turned::Pixels(turning) => turned(state, turning, reply),
            Turned::Discarded(cleared) => Ok(Step::Done(done(cleared))),
        }
    }
}

/// 回した後の答え。`cleared` なら最後のエラーを 0 にする。
const fn done(cleared: bool) -> Answer {
    let mut answered = answer(Status::Ok);
    if cleared {
        answered.error = Some(WinError::SUCCESS);
    }
    answered
}

/// 確保した画素へ回した画素を書き、絵をそこへ移す。
fn turned(mut state: State<'_>, next: Turning, reply: Option<Vec<u32>>) -> Result<Step<Need, Turned>, Halt> {
    let taken = match take(&mut state, next.image, reply)? {
        Ok(taken) => taken,
        Err(answered) => return Ok(Step::Done(answered)),
    };
    // 回した絵はメモリの絵になり、GIF のプロパティは持ち続ける (guest/gdipfrr.golden)。
    let mut taken = taken;
    // GIF のプロパティをまだ読んでいなければ読み、最後のエラーが 0 になる。
    let cleared = taken.animated.as_ref().is_some_and(Animated::unread);
    taken.animated = taken.animated.map(Animated::turned);
    let Some(turn) = Turn::of(next.kind) else { return Err(Halt::Broken(lost())) };
    let resolution = match taken.on_turn {
        OnTurn::Forgets => Resolution::SCREEN,
        OnTurn::Keeps if turn.swaps() => taken.resolution.swapped(),
        OnTurn::Keeps => taken.resolution,
    };
    let plane = Plane { scan0: taken.block, ..next.plane };
    write_turned(&mut state, (&taken.plane, &plane), turn)?;
    let (_, left) = adopt(&mut state, next.image, &taken, (plane, resolution, plane.format.image_flags()))?;
    // 回した絵はメモリの絵になる (guest/gdipraw.golden)
    if let Some(sheet) = state.images.get(&next.image).and_then(|image| state.sheets.held.get_mut(&image.sheet)) {
        (sheet.raw, sheet.on_turn) = (RawFormat::Memory, OnTurn::Keeps);
    }
    // 絵ごとに替えた解像度も入れ替わる
    if turn.swaps()
        && let Some(image) = state.images.get_mut(&next.image)
    {
        image.set = image.set.map(Resolution::swapped);
    }
    Ok(match left {
        Some(discard) => Step::Ask(Need::Discard(discard), Turned::Discarded(cleared)),
        None => Step::Done(done(cleared)),
    })
}

/// 画素 `from` を回して `to` へ書く。行の画素の外の桁は 0。
fn write_turned(state: &mut State<'_>, (from, to): (&Plane, &Plane), turn: Turn) -> Result<(), Halt> {
    let size = Size { width: from.width, height: from.height };
    let mut rows = Vec::new();
    for y in 0..from.height {
        rows.push(state.guest.read_vec(place(from, 0, y), from.span(from.width))?);
    }
    let bits = from.format.bits();
    let broken = || Halt::Broken(lost());
    for y in 0..to.height {
        let mut row = vec![0; to.span(to.width)];
        for x in 0..to.width {
            let source = turn.source(Point { x, y }, size).ok_or_else(broken)?;
            let line = usize::try_from(source.y).ok().and_then(|line| rows.get(line)).ok_or_else(broken)?;
            copy_pixel(bits, Column { row: line, x: source.x }, Column { row: &mut row, x }).ok_or_else(broken)?;
        }
        state.guest.write(place(to, 0, y), &row)?;
    }
    Ok(())
}
