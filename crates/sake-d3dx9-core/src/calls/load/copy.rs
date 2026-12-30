//! D3DXLoadSurfaceFromSurface。
//!
//! 二つの面の形を聞き、矩形の大きさが同じで色抜きが無ければ装置を聞いて、置き場で写し方を選ぶ (guest/d3dxsurf.golden)。
//! 書く面も読む面も既定の置き場なら StretchRect、主記憶から既定の置き場へなら UpdateSurface。他は読む面をロックし、
//! D3DXLoadSurfaceFromMemory と同じ順で書いて、読む面を解く。

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Reporting, Returned};
use sake_winapi::step::{Answer, Halt, Step as Made};

use super::surface::{ADD_REF, DESC_BYTES, GET_DESC, LOCK_RECT, Locked, RELEASE, UNLOCK_RECT, invoke, word};
use super::{After, Job, Loading, Math, Need, Next, Request, Rows, Source, surface};
use crate::address::signed_extent;
use crate::calls::outside::INVALIDCALL;
use crate::calls::{read_words, refused};
use crate::cases::D3dx9Case;
use crate::dxt::Codec;

mod shapes;

pub use shapes::{Call, Desc, Pair, Tail};
use shapes::{Pool, Way, inside, way};

/// D3DLOCK_READONLY と D3DLOCK_NOSYSLOCK。
const READ_LOCK: u32 = 0x810;
/// IDirect3DSurface9 の表の GetDevice の欄。
const GET_DEVICE: u32 = 3;
/// IDirect3DDevice9 の表の TestCooperativeLevel の欄。
const TEST_COOPERATIVE_LEVEL: u32 = 3;
/// IDirect3DDevice9 の表の UpdateSurface の欄。
const UPDATE_SURFACE: u32 = 30;
/// IDirect3DDevice9 の表の StretchRect の欄。
const STRETCH_RECT: u32 = 34;
/// D3DTEXF_NONE。
const NO_FILTER: u32 = 0;

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// 書く面の GetDesc。
    TargetDescribed { call: Call },
    /// 読む面の GetDesc。
    SourceDescribed { call: Call, target: Desc },
    /// 読む面の GetDevice。
    Device { call: Call, pair: Pair },
    /// 装置の StretchRect か UpdateSurface。
    Copied { device: u32 },
    /// 装置の Release。この後で呼び出しは終わる。
    Done,
    /// 装置の Release。この後で読む面をロックする。
    Dropped { call: Call, pair: Pair },
    /// ロックする前の、読む面の二度目の GetDesc。
    Redescribed { call: Call, pair: Pair },
    /// 読む面の LockRect。
    Locked {
        call: Call,
        pair: Pair,
        /// 読む矩形。
        rect: [u32; 4],
    },
    /// 読む面の AddRef。
    Held {
        call: Call,
        pair: Pair,
        rect: [u32; 4],
        /// ロックした所。
        locked: Locked,
    },
    /// 解く前の、読む面の GetDevice。
    Asked {
        tail: Tail,
        /// 読み込みの答え。
        answer: u32,
    },
    /// 装置の TestCooperativeLevel。
    Cooperated { tail: Tail, answer: u32, device: u32 },
    /// 解く前の装置の Release。
    Unheld { tail: Tail, answer: u32 },
    /// 読む面の UnlockRect。
    Unlocked { source: u32, answer: u32 },
    /// 読む面の Release。
    Released { answer: u32 },
}

/// `object` の方法を呼んで `step` で待つ。
fn ask(mut state: Math<'_>, object: u32, number: u32, rest: Vec<Argument>, step: Step) -> Next {
    let call = invoke(&mut state, object, number, rest)?;
    Ok(Made::Ask(Need::Call(call), Loading::Copy(step)))
}

fn describe(state: Math<'_>, surface: u32, step: Step) -> Next {
    ask(state, surface, GET_DESC, vec![Argument::Block(vec![0; DESC_BYTES])], step)
}

/// 書く面の形を聞くところから始める。
pub(super) fn begin(state: Math<'_>, call: Call) -> Next {
    describe(state, call.target, Step::TargetDescribed { call })
}

/// 矩形を引数の中身にする。
fn block(words: &[u32]) -> Argument {
    Argument::Block(words.iter().flat_map(|word| word.to_le_bytes()).collect())
}

/// 装置か面を一つ受け取る呼び出しの出力先。
fn found() -> Vec<Argument> {
    vec![Argument::Block(vec![0; 4])]
}

fn desc(reply: &Returned) -> Result<Desc, Halt> {
    // GetDesc の失敗は見ない (渡した中身は 0 のまま)。
    Ok(Desc { format: word(reply, 0, 0)?, pool: word(reply, 0, 3)?, width: word(reply, 0, 6)?, height: word(reply, 0, 7)? })
}

/// 番地の矩形か面の全体。
fn rect_or_whole(guest: &mut Guest<'_>, at: Va, of: Desc) -> Result<[u32; 4], Halt> {
    if at.get() == 0 {
        return Ok([0, 0, of.width, of.height]);
    }
    read_words(guest, at)
}

const fn sized([left, top, right, bottom]: [u32; 4]) -> sake_geom::Rect<u32> {
    sake_geom::Rect { left, top, right, bottom }
}

/// 待っていた方法が戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めないか、測っていない失敗なら止める
/// - 後: 次の方法の呼び出しか、頼みの答え @test(tests::surfaces_in_the_default_pool_are_stretched)
pub(super) fn returned(state: Math<'_>, step: Step, reply: &Returned) -> Next {
    let succeeded = reply.value.cast_signed() >= 0;
    let checked = |case| if succeeded { Ok(()) } else { Err(refused(case)) };
    match step {
        Step::TargetDescribed { call } => {
            let target = desc(reply)?;
            describe(state, call.source, Step::SourceDescribed { call, target })
        }
        Step::SourceDescribed { call, target } => compare(state, call, Pair { target, source: desc(reply)? }),
        Step::Device { call, pair } => {
            checked(D3dx9Case::UnmeasuredSurfaceCopy)?;
            copy(state, call, pair, word(reply, 0, 0)?)
        }
        Step::Copied { device } => {
            checked(D3dx9Case::UnmeasuredSurfaceCopy)?;
            let mut state = state;
            let invoke = invoke(&mut state, device, RELEASE, Vec::new())?;
            let report = Reporting { error: Some(WinError::MOD_NOT_FOUND.number()), invoke };
            Ok(Made::Ask(Need::Report(report), Loading::Copy(Step::Done)))
        }
        Step::Done => Ok(Made::Done(Answer::new(0))),
        Step::Dropped { call, pair } => describe(state, call.source, Step::Redescribed { call, pair }),
        Step::Redescribed { call, pair } => lock(state, call, Pair { source: desc(reply)?, ..pair }),
        Step::Locked { call, pair, rect } => {
            checked(D3dx9Case::UnlockableSurface)?;
            let locked = Locked { pitch: word(reply, 0, 0)?, bits: word(reply, 0, 1)? };
            ask(state, call.source, ADD_REF, Vec::new(), Step::Held { call, pair, rect, locked })
        }
        Step::Held { call, pair, rect, locked } => write(state, call, pair, rect, locked),
        Step::Asked { tail, answer } => {
            checked(D3dx9Case::UnmeasuredSurfaceCopy)?;
            let device = word(reply, 0, 0)?;
            ask(state, device, TEST_COOPERATIVE_LEVEL, Vec::new(), Step::Cooperated { tail, answer, device })
        }
        Step::Cooperated { tail, answer, device } => ask(state, device, RELEASE, Vec::new(), Step::Unheld { tail, answer }),
        Step::Unheld { tail, answer } => unlock(state, tail.source, answer),
        Step::Unlocked { source, answer } => ask(state, source, RELEASE, Vec::new(), Step::Released { answer }),
        Step::Released { answer } => Ok(Made::Done(Answer::new(answer))),
    }
}

/// 二つの面の形を聞いた後。矩形の大きさが同じで色抜きが無ければ装置を聞く。
fn compare(mut state: Math<'_>, call: Call, pair: Pair) -> Next {
    let to = rect_or_whole(&mut state.guest, call.to, pair.target)?;
    let from = rect_or_whole(&mut state.guest, call.from, pair.source)?;
    let same = signed_extent(sized(to)) == signed_extent(sized(from));
    if same && call.key == 0 {
        if !inside(to, pair.target) || !inside(from, pair.source) {
            return Err(refused(D3dx9Case::UnmeasuredRect));
        }
        return ask(state, call.source, GET_DEVICE, found(), Step::Device { call, pair });
    }
    if Pool::read(pair.source.pool) == Some(Pool::Default) && Pool::read(pair.target.pool) != Some(Pool::Default) {
        return Err(refused(D3dx9Case::UnmeasuredSurfaceCopy));
    }
    describe(state, call.source, Step::Redescribed { call, pair })
}

/// 装置 `device` を聞いた後。
fn copy(mut state: Math<'_>, call: Call, pair: Pair, device: u32) -> Next {
    let to = rect_or_whole(&mut state.guest, call.to, pair.target)?;
    let from = rect_or_whole(&mut state.guest, call.from, pair.source)?;
    let next = Step::Copied { device };
    match way(pair).ok_or(refused(D3dx9Case::UnmeasuredSurfaceCopy))? {
        Way::Stretch => {
            let args = vec![Argument::Value(call.source), block(&from), Argument::Value(call.target), block(&to), Argument::Value(NO_FILTER)];
            ask(state, device, STRETCH_RECT, args, next)
        }
        Way::Update => {
            let [left, top, ..] = to;
            let args = vec![Argument::Value(call.source), block(&from), Argument::Value(call.target), block(&[left, top])];
            ask(state, device, UPDATE_SURFACE, args, next)
        }
        Way::Locks => ask(state, device, RELEASE, Vec::new(), Step::Dropped { call, pair }),
    }
}

/// 読む矩形を確かめてロックする。
fn lock(mut state: Math<'_>, call: Call, pair: Pair) -> Next {
    let rect = rect_or_whole(&mut state.guest, call.from, pair.source)?;
    if !inside(rect, pair.source) {
        return Ok(Made::Done(Answer::new(INVALIDCALL)));
    }
    let whole = rect == [0, 0, pair.source.width, pair.source.height];
    if !whole && Codec::from_code(pair.source.format).is_some() {
        return Err(refused(D3dx9Case::UnmeasuredRect));
    }
    let given = if whole { Argument::Value(0) } else { block(&rect) };
    let args = vec![Argument::Block(vec![0; 8]), given, Argument::Value(READ_LOCK)];
    ask(state, call.source, LOCK_RECT, args, Step::Locked { call, pair, rect })
}

/// 読む面をロックした画素を、書く面に読み込む。
fn write(mut state: Math<'_>, call: Call, pair: Pair, rect: [u32; 4], locked: Locked) -> Next {
    let size = signed_extent(sized(rect)).ok_or(refused(D3dx9Case::UnmeasuredRect))?;
    let request = Request { surface: call.target, to: call.to, from: [0, 0, size.width, size.height], filter: call.filter, key: call.key };
    // ロックした番地は矩形の左上を指す。
    let source = Source::Surface(Rows { at: Va::new(locked.bits), format: pair.source.format, pitch: locked.pitch });
    let asks_device = Pool::read(pair.source.pool) == Some(Pool::Default) && Pool::read(pair.target.pool) != Some(Pool::Default);
    let job = Job { request, source, after: After::Surface(Tail { source: call.source, asks_device }) };
    let invoke = invoke(&mut state, call.target, GET_DESC, vec![Argument::Block(vec![0; DESC_BYTES])])?;
    let report = Reporting { error: Some(WinError::MOD_NOT_FOUND.number()), invoke };
    Ok(Made::Ask(Need::Report(report), Loading::Surface(job, surface::Stage::Described)))
}

/// 書く面への読み込みが答え `answer` で終わった。読む面を解く。
pub(super) fn loaded(state: Math<'_>, tail: Tail, answer: u32) -> Next {
    if tail.asks_device {
        return ask(state, tail.source, GET_DEVICE, found(), Step::Asked { tail, answer });
    }
    unlock(state, tail.source, answer)
}

fn unlock(state: Math<'_>, source: u32, answer: u32) -> Next {
    ask(state, source, UNLOCK_RECT, Vec::new(), Step::Unlocked { source, answer })
}
