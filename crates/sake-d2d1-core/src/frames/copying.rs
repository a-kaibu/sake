//! ID2D1Bitmap::CopyFromRenderTarget。描画先の溜めた命令を画素にしてから写す。面のビットマップは画素を読んで写し、写し先を書き戻す。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::RECREATE_TARGET;
use crate::bitmaps::{Bitmaps, Held, copy};
use crate::canvases::clips::Targets;
use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::drawing::refused;
use crate::surfaces::{Replied, Wanting};

/// D2DERR_RENDER_TARGET_HAS_LAYER_OR_CLIPRECT。
const CLIPPED: u32 = 0x8899_0017;

/// 描画先と、写し先のビットマップ。
pub trait Snapshots: Targets + Bitmaps {}

impl<T: Targets + Bitmaps> Snapshots for T {}

/// 写す方法の借りる状態。
pub struct Snapshot<'a> {
    /// 描画先とビットマップ。
    pub objects: &'a mut dyn Snapshots,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 呼び出しの引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Taken {
    /// 写し先のビットマップ。
    this: u32,
    /// 写し先の位置の番地。
    point: u32,
    /// 描画先。
    from: u32,
    /// 写す範囲の番地。
    source: u32,
}

/// 途中の写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Taking {
    /// 命令を画素にした後。`fault` は描画先の覚えていた誤り。
    Settled {
        /// 呼び出し。
        taken: Taken,
        /// 誤り。
        fault: Option<u32>,
    },
    /// 写し元の面の画素を読んだ後。
    Loaded {
        /// 呼び出し。
        taken: Taken,
        /// 写し元のビットマップ。
        bitmap: u32,
    },
    /// 写し先の面の画素を読んだ後。
    Ready {
        /// 呼び出し。
        taken: Taken,
        /// 写し元のビットマップ。
        bitmap: u32,
    },
    /// 写し先を書き戻した後に答える。
    Stored(Answer),
}

type Stepped = Result<Step<Wanting, Taking>, Halt>;

const fn done(value: u32) -> Stepped {
    Ok(Step::Done(Answer::new(value)))
}

/// 描画先の描く先のビットマップから写し始める。
fn taking(snapshot: Snapshot<'_>, taken: Taken) -> Stepped {
    let drawn = snapshot.objects.drawn(taken.from).ok_or_else(|| refused(D2d1Case::NotObject))?;
    let Some(bitmap) = drawn.place.bitmap() else { return done(RECREATE_TARGET) };
    if bitmap == taken.this {
        return done(E_INVALIDARG);
    }
    if snapshot.objects.surfaced(bitmap)? { Ok(Step::Ask(Wanting::Snapshot(bitmap), Taking::Loaded { taken, bitmap })) } else { loaded(snapshot, taken, bitmap) }
}

/// 写し元を読んだ後、写し先の画素を用意する。
fn loaded(snapshot: Snapshot<'_>, taken: Taken, bitmap: u32) -> Stepped {
    if snapshot.objects.surfaced(taken.this)? { Ok(Step::Ask(Wanting::Snapshot(taken.this), Taking::Ready { taken, bitmap })) } else { copied(snapshot, taken, bitmap) }
}

/// 写して、面の画素を使ったなら書き戻す。失敗したら読んだ画素を捨てる。
fn copied(snapshot: Snapshot<'_>, taken: Taken, bitmap: u32) -> Stepped {
    let Snapshot { objects, mut guest } = snapshot;
    let surfaced = objects.surfaced(taken.this)? | objects.surfaced(bitmap)?;
    let image = objects.image(bitmap)?.clone();
    let held = Held { bitmaps: &mut *objects, guest: guest.reborrow() };
    match copy(held, (ComObject(taken.this), Va::new(taken.point)), &image, Va::new(taken.source)) {
        Ok(answer) if surfaced => Ok(Step::Ask(Wanting::Store(taken.this), Taking::Stored(answer))),
        Ok(answer) => Ok(Step::Done(answer)),
        Err(halt) => {
            objects.forget();
            Err(halt)
        }
    }
}

/// ID2D1Bitmap::CopyFromRenderTarget。
pub struct CopyFromRenderTarget;

impl Operation for CopyFromRenderTarget {
    type Args = (ComObject, Va, ComObject, Va);
    type State<'a> = Snapshot<'a>;
    type Ask = Wanting;
    type Next = Taking;

    /// # 契約
    /// - 拒む: ビットマップか描画先でない
    /// - 後: 誤りが無くて切り抜きを積んでいれば、画素にせずに D2DERR_RENDER_TARGET_HAS_LAYER_OR_CLIPRECT。他は溜めた命令を画素にする頼み @test(sake_d2d1_core::frames::copying::tests::the_target_is_settled_then_copied) @test(sake::guests d2dpaint::the_default_host_matches_windows)
    fn start(snapshot: Snapshot<'_>, (this, point, from, source): Self::Args) -> Stepped {
        snapshot.objects.shape(this.0)?;
        let drawn = snapshot.objects.drawn(from.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
        let fault = drawn.scene.fault().map(|fault| fault.code);
        if fault.is_none() && drawn.scene.depth() != 0 {
            return done(CLIPPED);
        }
        let taken = Taken { this: this.0, point: point.get(), from: from.0, source: source.get() };
        Ok(Step::Ask(Wanting::Settle(from.0), Taking::Settled { taken, fault }))
    }

    /// # 契約
    /// - 後: 覚えていた誤りはその HRESULT。描く先の無い文脈は D2DERR_RECREATE_TARGET。描く先そのものへは E_INVALIDARG。形式が違えば E_INVALIDARG、他は範囲を写して S_OK @test(sake_d2d1_core::frames::copying::tests::the_target_is_settled_then_copied) @test(sake::guests d2dbitmap::the_default_host_matches_windows) @test(sake::guests d2doffrender::the_default_host_matches_windows)
    fn resume(snapshot: Snapshot<'_>, underway: Taking, _: Replied) -> Stepped {
        match underway {
            Taking::Settled { fault: Some(code), .. } => done(code),
            Taking::Settled { taken, fault: None } => taking(snapshot, taken),
            Taking::Loaded { taken, bitmap } => loaded(snapshot, taken, bitmap),
            Taking::Ready { taken, bitmap } => copied(snapshot, taken, bitmap),
            Taking::Stored(answer) => Ok(Step::Done(answer)),
        }
    }
}

#[cfg(test)]
mod tests;
