//! TabbedTextOutA: 文字とタブの位置を読み、幅と DC の状態を尋ね、塗りと文字を順に頼む。

use sake_core::end::Case;
use sake_gdi32_core::surface::Area;
use sake_gdi32_core::textdraw::Segment;
use sake_geom::Point;
use sake_save::Save;
use sake_winapi::args::{Coord, DataLength, Hdc, Index};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Place, Refusal, Stops, placed, split};
use crate::cases::User32Case;

/// 読む文字の数の上限。
const TEXT_LIMIT: u32 = 0x1_0000;
/// 読むタブの位置の数の上限。
const STOP_LIMIT: u32 = 0x400;
/// TA_UPDATECP。
const UPDATE_POSITION: u32 = 1;
/// TA_UPDATECP と TA_CENTER (TA_RIGHT を含む) のビット。
const HORIZONTAL: u32 = 7;

/// 描く前の DC の状態と、区切りの幅。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Measured {
    /// tmHeight。
    pub height: i32,
    /// 平均の文字の幅 (ダイアログの基準の単位の幅)。
    pub average: i32,
    /// 区切りごとの幅。
    pub widths: Vec<i32>,
    /// 背景を塗る (OPAQUE) か。
    pub opaque: bool,
    /// DC の TA_* の印。
    pub align: u32,
}

/// 頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// DC `dc` の状態と、区切り `segments` の幅を尋ねる。
    Measure {
        /// DC。
        dc: u32,
        /// タブで分けた文字のバイト。
        segments: Vec<Vec<u8>>,
    },
    /// DC `dc` に区切りを順に描く。
    Draw {
        /// DC。
        dc: u32,
        /// 区切り。
        pieces: Vec<Segment>,
        /// 描く間の TA_* の印 (TA_RIGHT と TA_CENTER を外したもの)。
        during: u32,
        /// 描いた後に戻す TA_* の印。
        after: u32,
    },
}

/// [`Request`] の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// [`Request::Measure`] の答え。
    Measured(Measured),
    /// 描いた。
    Drawn,
}

impl Ask for Request {
    type Reply = Reply;
}

/// 尋ねた後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 幅を尋ねた。
    Measure {
        /// DC。
        dc: u32,
        /// 引数の左。
        x: i32,
        /// 引数の上。
        y: i32,
        /// タブの原点。
        origin: i32,
        /// タブの位置。
        stops: Vec<i32>,
        /// タブで分けた文字のバイト。
        segments: Vec<Vec<u8>>,
    },
    /// 描いた。
    Draw {
        /// 返す値。
        answer: u32,
    },
}

/// TabbedTextOutA の借りる状態。
pub struct Tabbing<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `TabbedTextOutA(DC, x, y, 文字列, 長さ, 位置の数, 位置, 原点)`。
pub struct TabbedTextOut;

/// 扱わない使い方。
fn refused() -> Halt {
    Halt::Refused(Case::from(User32Case::UnmeasuredTabbedText))
}

/// 歩み。
type Walk = Result<Step<Request, Next>, Halt>;

impl Operation for TabbedTextOut {
    type Args = (Hdc, Coord, Coord, Va, DataLength, Index, Va, Coord);
    type State<'a> = Tabbing<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut view: Tabbing<'_>, (dc, x, y, text, count, number, at, origin): Self::Args) -> Walk {
        if count.0 == 0 {
            return Ok(Step::Done(Answer::new(0)));
        }
        if count.0 > TEXT_LIMIT {
            return Err(refused());
        }
        let bytes = view.guest.read_vec(text, usize::try_from(count.0).map_err(|_| refused())?)?;
        let segments = split(bytes);
        let number = Some(number.0).filter(|number| *number <= STOP_LIMIT).ok_or_else(refused)?;
        let mut stops = Vec::new();
        if at.get() != 0 {
            let raw = view.guest.read_vec(at, usize::try_from(number.saturating_mul(4)).map_err(|_| refused())?)?;
            stops.extend(raw.as_chunks::<4>().0.iter().map(|word| i32::from_le_bytes(*word)));
        }
        if matches!(stops.as_slice(), [0]) {
            return Err(refused());
        }
        Ok(Step::Ask(Request::Measure { dc: dc.0, segments: segments.clone() }, Next::Measure { dc: dc.0, x: x.0, y: y.0, origin: origin.0, stops, segments }))
    }

    fn resume(_: Tabbing<'_>, next: Next, reply: Reply) -> Walk {
        match (next, reply) {
            (Next::Measure { dc, x, y, origin, stops, segments }, Reply::Measured(measured)) => {
                if measured.align & !HORIZONTAL != 0 {
                    return Err(refused());
                }
                let every = measured.average.checked_mul(8).filter(|every| *every > 0).ok_or_else(refused)?;
                let places = placed(&measured.widths, Stops { at: &stops, origin, every }, x).map_err(|Refusal::Unmeasured| refused())?;
                let end = places.last().map(|place| place.end).ok_or_else(refused)?;
                let pieces = drawn(&places, segments, &measured, (x, y)).ok_or_else(refused)?;
                let answer = packed(end.checked_sub(x).ok_or_else(refused)?, measured.height);
                Ok(Step::Ask(Request::Draw { dc, pieces, during: measured.align & UPDATE_POSITION, after: measured.align }, Next::Draw { answer }))
            }
            (Next::Draw { answer }, Reply::Drawn) => Ok(Step::Done(Answer::fail(WinError::SUCCESS, answer))),
            (Next::Measure { .. }, Reply::Drawn) | (Next::Draw { .. }, Reply::Measured(_)) => Err(Halt::Broken(sake_core::end::Broken::State("TabbedTextOut の尋ねと違う答え"))),
        }
    }
}

/// 下の語が幅、上の語が高さ。
const fn packed(width: i32, height: i32) -> u32 {
    let [a, b, ..] = width.to_le_bytes();
    let [c, d, ..] = height.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// 区切りごとの塗りと文字。塗りは前の終わりから区切りの終わりまで。
fn drawn(places: &[Place], segments: Vec<Vec<u8>>, measured: &Measured, (x, y): (i32, i32)) -> Option<Vec<Segment>> {
    let bottom = y.checked_add(measured.height)?;
    let mut from = x;
    let mut pieces = Vec::with_capacity(places.len());
    for (place, bytes) in places.iter().zip(segments) {
        let area = Area { left: i64::from(from.min(place.end)), top: i64::from(y.min(bottom)), right: i64::from(from.max(place.end)), bottom: i64::from(y.max(bottom)) };
        pieces.push(Segment { at: Point { x: i64::from(place.start), y: i64::from(y) }, opaque: measured.opaque.then_some(area), bytes });
        from = place.end;
    }
    Some(pieces)
}
