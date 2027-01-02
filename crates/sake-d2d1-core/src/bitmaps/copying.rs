//! 面のビットマップを写し元か写し先にする CopyFromMemory と CopyFromBitmap。面の画素を読ませてから写し、写し先を書き戻す。
//!
//! 写しは呼んだ時の面の画素に効き、描く先に溜めた命令は後で描く (guest/d2doffcopy.golden)。

use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Held, copy_from_bitmap, copy_from_memory};
use crate::cases::E_INVALIDARG;
use crate::surfaces::{Replied, Wanting};

/// どの方法を、どの引数の語で呼んだか。
#[derive(Clone, Copy, Debug, Save)]
enum Call {
    /// CopyFromMemory。
    Memory { this: u32, place: u32, from: u32, pitch: u32 },
    /// CopyFromBitmap。
    Bitmap { this: u32, point: u32, from: u32, source: u32 },
}

/// 次にすること。
#[derive(Clone, Copy, Debug, Save)]
enum Stage {
    /// 写し先の面の画素を読む。
    Load(Call),
    /// 写す。
    Copy(Call),
    /// 写し先を書き戻した後に答える。
    Answer(Answer),
}

/// 途中の写し。
#[derive(Clone, Copy, Debug, Save)]
pub struct Copying {
    /// 次にすること。
    stage: Stage,
}

type Copied = Result<Step<Wanting, Copying>, Halt>;

const fn ask(wanted: Wanting, stage: Stage) -> Copied {
    Ok(Step::Ask(wanted, Copying { stage }))
}

/// 写し先の画素を用意する。面のビットマップでなければすぐに写す。
fn loaded(held: Held<'_>, call: Call) -> Copied {
    let (Call::Memory { this, .. } | Call::Bitmap { this, .. }) = call;
    if held.bitmaps.surfaced(this)? { ask(Wanting::Snapshot(this), Stage::Copy(call)) } else { copied(held, call) }
}

/// 写して、面の画素を使ったなら書き戻す。失敗したら読んだ画素を捨てる。
fn copied(held: Held<'_>, call: Call) -> Copied {
    let Held { bitmaps, mut guest } = held;
    let (this, surfaced) = match call {
        Call::Memory { this, .. } => (this, bitmaps.surfaced(this)?),
        Call::Bitmap { this, from, .. } => (this, bitmaps.surfaced(this)? | bitmaps.surfaced(from)?),
    };
    let held = Held { bitmaps: &mut *bitmaps, guest: guest.reborrow() };
    let answer = match call {
        Call::Memory { this, place, from, pitch } => copy_from_memory(held, (ComObject(this), Va::new(place), Va::new(from), DataLength(pitch))),
        Call::Bitmap { this, point, from, source } => copy_from_bitmap(held, (ComObject(this), Va::new(point), ComObject(from), Va::new(source))),
    };
    match answer {
        Ok(answer) if surfaced => ask(Wanting::Store(this), Stage::Answer(answer)),
        Ok(answer) => Ok(Step::Done(answer)),
        Err(halt) => {
            bitmaps.forget();
            Err(halt)
        }
    }
}

fn next(held: Held<'_>, copying: Copying) -> Copied {
    match copying.stage {
        Stage::Load(call) => loaded(held, call),
        Stage::Copy(call) => copied(held, call),
        Stage::Answer(answer) => Ok(Step::Done(answer)),
    }
}

/// ID2D1Bitmap::CopyFromMemory。
pub struct CopyFromMemory;

impl Operation for CopyFromMemory {
    type Args = (ComObject, Va, Va, DataLength);
    type State<'a> = Held<'a>;
    type Ask = Wanting;
    type Next = Copying;

    /// # 契約
    /// - 拒む: [`copy_from_memory`] の拒むものと、描けない面のビットマップ
    /// - 後: 面のビットマップは画素を読んで写して書き戻す @test(sake_d2d1_core::bitmaps::tests::surfaces_are_loaded_and_stored) @test(sake::guests d2doffcopy::the_default_host_matches_windows)
    fn start(held: Held<'_>, (this, place, from, pitch): Self::Args) -> Copied {
        loaded(held, Call::Memory { this: this.0, place: place.get(), from: from.get(), pitch: pitch.0 })
    }

    /// # 契約
    /// - 後: 途中の写しを進める @test(sake_d2d1_core::bitmaps::tests::surfaces_are_loaded_and_stored)
    fn resume(held: Held<'_>, copying: Copying, _: Replied) -> Copied {
        next(held, copying)
    }
}

/// ID2D1Bitmap::CopyFromBitmap。
pub struct CopyFromBitmap;

impl Operation for CopyFromBitmap {
    type Args = (ComObject, Va, ComObject, Va);
    type State<'a> = Held<'a>;
    type Ask = Wanting;
    type Next = Copying;

    /// # 契約
    /// - 拒む: [`copy_from_bitmap`] の拒むものと、描けない面のビットマップ
    /// - 後: 面の元と先は画素を読んで写し、先を書き戻す。自分自身からは E_INVALIDARG @test(sake_d2d1_core::bitmaps::tests::surfaces_are_loaded_and_stored) @test(sake::guests d2doffcopy::the_default_host_matches_windows)
    fn start(held: Held<'_>, (this, point, from, source): Self::Args) -> Copied {
        let call = Call::Bitmap { this: this.0, point: point.get(), from: from.0, source: source.get() };
        if this == from && held.bitmaps.surfaced(this.0)? {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        if held.bitmaps.surfaced(from.0)? { ask(Wanting::Snapshot(from.0), Stage::Load(call)) } else { loaded(held, call) }
    }

    /// # 契約
    /// - 後: 途中の写しを進める @test(sake_d2d1_core::bitmaps::tests::surfaces_are_loaded_and_stored)
    fn resume(held: Held<'_>, copying: Copying, _: Replied) -> Copied {
        next(held, copying)
    }
}
