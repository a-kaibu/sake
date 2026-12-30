//! ID2D1Bitmap::CopyFromRenderTarget。描画先の溜めた命令を画素にしてから写す。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Drawn, RECREATE_TARGET};
use crate::bitmaps::{Bitmaps, Held, copy};
use crate::canvases::clips::Targets;
use crate::cases::D2d1Case;
use crate::drawing::refused;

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

/// 命令を画素にした後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Taking {
    /// 写し先のビットマップ。
    this: u32,
    /// 写し先の位置の番地。
    point: u32,
    /// 描画先。
    from: u32,
    /// 写す範囲の番地。
    source: u32,
    /// 描画先の覚えていた誤り。
    fault: Option<u32>,
}

type Stepped = Result<Step<Drawn, Taking>, Halt>;

/// ID2D1Bitmap::CopyFromRenderTarget。
pub struct CopyFromRenderTarget;

impl Operation for CopyFromRenderTarget {
    type Args = (ComObject, Va, ComObject, Va);
    type State<'a> = Snapshot<'a>;
    type Ask = Drawn;
    type Next = Taking;

    /// # 契約
    /// - 拒む: ビットマップか描画先でない
    /// - 後: 誤りが無くて切り抜きを積んでいれば、画素にせずに D2DERR_RENDER_TARGET_HAS_LAYER_OR_CLIPRECT。他は溜めた命令を画素にする頼み @test(sake_d2d1_core::frames::copying::tests::the_target_is_settled_then_copied) @test(sake::guests d2dpaint::the_default_host_matches_windows)
    fn start(snapshot: Snapshot<'_>, (this, point, from, source): Self::Args) -> Stepped {
        snapshot.objects.image(this.0)?;
        let drawn = snapshot.objects.drawn(from.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
        let fault = drawn.scene.fault().map(|fault| fault.code);
        if fault.is_none() && drawn.scene.depth() != 0 {
            return Ok(Step::Done(Answer::new(CLIPPED)));
        }
        let next = Taking { this: this.0, point: point.get(), from: from.0, source: source.get(), fault };
        Ok(Step::Ask(Drawn::Settle(from.0), next))
    }

    /// # 契約
    /// - 後: 覚えていた誤りはその HRESULT。描く先の無い文脈は D2DERR_RECREATE_TARGET。形式が違えば E_INVALIDARG、他は範囲を写して S_OK @test(sake_d2d1_core::frames::copying::tests::the_target_is_settled_then_copied) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
    fn resume(snapshot: Snapshot<'_>, taking: Taking, _: Returned) -> Stepped {
        let Taking { this, point, from, source, fault } = taking;
        if let Some(code) = fault {
            return Ok(Step::Done(Answer::new(code)));
        }
        let drawn = snapshot.objects.drawn(from).ok_or_else(|| refused(D2d1Case::NotObject))?;
        let Some(bitmap) = drawn.place.bitmap() else { return Ok(Step::Done(Answer::new(RECREATE_TARGET))) };
        let image = snapshot.objects.image(bitmap)?.clone();
        let held = Held { bitmaps: snapshot.objects, guest: snapshot.guest };
        copy(held, (ComObject(this), Va::new(point)), &image, Va::new(source)).map(Step::Done)
    }
}

#[cfg(test)]
mod tests;
