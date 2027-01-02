//! 持つ物を替えて、前の物の参照を返す方法。

use sake_winapi::args::{Bool32, ComObject, Index};
use sake_winapi::guest::Guest;
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Cleaned, Cleanup, Releasing, calling, cleaned, released};
use crate::References;
use crate::bbrush::BitmapBrushes;
use crate::cases::D2d1Case;
use crate::drawing::refused;
use crate::effects::Effects;
use crate::handing::Owed;

#[cfg(test)]
mod tests;

/// ビットマップのブラシと、その持つビットマップ。
pub trait Rebinding: Releasing + References + BitmapBrushes + Effects {
    /// 番地 `at` の装置の物の属する装置。
    fn owner(&self, at: u32) -> Option<u32>;
    /// 番地 `at` のビットマップの属する装置。
    fn bitmap_owner(&self, at: u32) -> Option<u32>;
}

/// 持つ物を替える方法の借りる状態。
pub struct Swapping<'a> {
    /// 物の表。
    pub objects: &'a mut dyn Rebinding,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// ID2D1BitmapBrush::SetBitmap。
pub struct SetBitmap;

impl Operation for SetBitmap {
    type Args = (ComObject, ComObject);
    type State<'a> = Swapping<'a>;
    type Ask = Cleanup;
    type Next = Owed;

    /// # 契約
    /// - 拒む: 装置の物でないか、ビットマップのブラシでないか、ビットマップでない物。他の装置のビットマップ
    /// - 後: 新しいビットマップの参照を一つ持ち、前のビットマップの参照を返す @test(sake_d2d1_core::release::rebinding::tests::the_old_bitmap_is_returned) @test(sake::guests d2dbbrush::the_default_host_matches_windows)
    fn start(swapping: Swapping<'_>, (this, held): Self::Args) -> Cleaned {
        let not_object = || refused(D2d1Case::NotObject);
        let device = swapping.objects.owner(this.0).ok_or_else(not_object)?;
        if held.0 != 0 {
            if swapping.objects.bitmap_owner(held.0).ok_or_else(not_object)? != device {
                return Err(refused(D2d1Case::UnmeasuredOptions));
            }
            swapping.objects.add_ref(held.0)?;
        }
        let brush = swapping.objects.bitmap_brush_mut(this.0).ok_or_else(not_object)?;
        let old = core::mem::replace(&mut brush.bitmap, held.0);
        if old == 0 {
            return Ok::<_, Halt>(Step::Done(Answer::new(0)));
        }
        cleaned(released(swapping.objects, old)?)
    }

    fn resume(mut swapping: Swapping<'_>, next: Owed, _returned: Returned) -> Cleaned {
        calling(&mut swapping.guest, next.rest)
    }
}

/// ID2D1Effect::SetInput。
pub struct SetInput;

impl Operation for SetInput {
    type Args = (ComObject, Index, ComObject, Bool32);
    type State<'a> = Swapping<'a>;
    type Ask = Cleanup;
    type Next = Owed;

    /// # 契約
    /// - 拒む: エフェクトでないか、同じ装置のビットマップでも二つ目の入力の Flood の出力でも NULL でもない物
    /// - 後: 入力の数を超える番号は何もしない。他は新しい入力 (NULL は無し) の参照を一つ持ち、前の入力の参照を返す @test(sake_d2d1_core::release::rebinding::tests::effect_inputs_are_held_once) @test(sake::guests d2dinputs::the_default_host_matches_windows)
    fn start(swapping: Swapping<'_>, (this, index, held, _invalidate): Self::Args) -> Cleaned {
        let not_object = || refused(D2d1Case::NotObject);
        let mut effect = swapping.objects.effect(this.0).copied().ok_or_else(not_object)?;
        if effect.slot(index.0).is_none() {
            return Ok::<_, Halt>(Step::Done(Answer::new(0)));
        }
        if held.0 != 0 {
            let device = swapping.objects.owner(this.0).ok_or_else(not_object)?;
            // Flood の出力は、Composite の上の入力だけを測った (guest/d2dcompose.golden)。
            let painted = index.0 == 1 && swapping.objects.flooded(held.0) && swapping.objects.owner(held.0) == Some(device);
            if swapping.objects.bitmap_owner(held.0) != Some(device) && !painted {
                return Err(refused(D2d1Case::UnmeasuredEffect));
            }
            swapping.objects.add_ref(held.0)?;
        }
        let input = swapping.objects.effect(this.0).and_then(|effect| effect.slot(index.0)).ok_or_else(|| refused(D2d1Case::UnmeasuredEffect))?;
        let old = core::mem::replace(input, held.0);
        if old == 0 {
            return Ok::<_, Halt>(Step::Done(Answer::new(0)));
        }
        cleaned(released(swapping.objects, old)?)
    }

    fn resume(mut swapping: Swapping<'_>, next: Owed, _returned: Returned) -> Cleaned {
        calling(&mut swapping.guest, next.rest)
    }
}
