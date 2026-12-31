//! ビットマップのブラシとレイヤーを作る方法。

use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::{Kept, Keeping, Made, Maker, Placed, ask, device, look, placed};
use crate::cases::E_INVALIDARG;
use crate::cases::WRONG_DOMAIN;
use crate::bbrush::{BitmapBrush, Modes, Sampling};
use crate::cases::D2d1Case;
use crate::drawing::{given, put, refused, words};
use crate::effects::Effect;

/// 出力先に NULL を書いて `failure` を返す。
pub(super) fn refuse(mut guest: Guest<'_>, out: Va, failure: u32) -> Made {
    put(&mut guest, out, &[0])?;
    Ok(Step::Done(Answer::new(failure)))
}

/// ビットマップのブラシを作る。補間の方式の範囲は `by` で決まる。
fn bitmap_brush(mut maker: Maker<'_>, (this, held, modes, properties, out): (ComObject, ComObject, Va, Va, Va), by: Sampling) -> Made {
    let device = device(&maker, this)?;
    given(&[out])?;
    if held.0 != 0 && maker.resources.bitmap_device(held.0).ok_or_else(|| refused(D2d1Case::NotObject))? != device {
        return refuse(maker.guest, out, WRONG_DOMAIN);
    }
    let modes = if modes.get() == 0 {
        Modes::PLAIN
    } else {
        let [across, down, sampling] = words::<3>(&mut maker.guest, modes)?;
        Modes { across, down, sampling }
    };
    if !modes.acceptable(by) {
        return refuse(maker.guest, out, E_INVALIDARG);
    }
    let look = look(&mut maker.guest, properties)?;
    ask(device, Kept::Bitmap(BitmapBrush { look, modes, bitmap: held.0, source: None }), out)
}

/// ID2D1RenderTarget::CreateBitmapBrush。
pub struct CreateBitmapBrush;

impl Operation for CreateBitmapBrush {
    type Args = (ComObject, ComObject, Va, Va, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 描画先でないか、ビットマップでない物か、NULL の出力先
    /// - 後: 別の装置のビットマップは D2DERR_WRONG_RESOURCE_DOMAIN、範囲の外の方式は E_INVALIDARG で出力先に NULL。他はブラシを頼む @test(sake_d2d1_core::made::tests::bitmap_brushes_are_checked) @test(sake::guests d2dbbrush::the_default_host_matches_windows)
    fn start(maker: Maker<'_>, args: Self::Args) -> Made {
        bitmap_brush(maker, args, Sampling::Bitmap)
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}

/// ID2D1DeviceContext::CreateBitmapBrush。
pub struct CreateContextBitmapBrush;

impl Operation for CreateContextBitmapBrush {
    type Args = (ComObject, ComObject, Va, Va, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: [`CreateBitmapBrush`] と同じ
    /// - 後: 補間の方式は D2D1_INTERPOLATION_MODE の範囲で、他は [`CreateBitmapBrush`] と同じ @test(sake_d2d1_core::made::tests::bitmap_brushes_are_checked) @test(sake::guests d2dbbrush::the_default_host_matches_windows)
    fn start(maker: Maker<'_>, args: Self::Args) -> Made {
        bitmap_brush(maker, args, Sampling::Interpolation)
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}

/// ID2D1DeviceContext::CreateImageBrush (ビットマップの画像)。
pub struct CreateImageBrush;

impl Operation for CreateImageBrush {
    type Args = (ComObject, ComObject, Va, Va, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 描画先でないか、ビットマップでない画像か、NULL の記述か出力先
    /// - 後: 別の装置のビットマップは D2DERR_WRONG_RESOURCE_DOMAIN、範囲の外の方式は E_INVALIDARG で出力先に NULL。他は元の範囲を持つブラシを頼む @test(sake_d2d1_core::made::tests::image_brushes_keep_their_source) @test(sake::guests d2dibrush::the_default_host_matches_windows)
    fn start(mut maker: Maker<'_>, (this, held, described, properties, out): Self::Args) -> Made {
        let device = device(&maker, this)?;
        given(&[described, out])?;
        if held.0 != 0 && maker.resources.bitmap_device(held.0).ok_or_else(|| refused(D2d1Case::NotObject))? != device {
            return refuse(maker.guest, out, WRONG_DOMAIN);
        }
        let [left, top, right, bottom, across, down, sampling] = words::<7>(&mut maker.guest, described)?;
        let modes = Modes { across, down, sampling };
        if !modes.acceptable(Sampling::Interpolation) {
            return refuse(maker.guest, out, E_INVALIDARG);
        }
        let look = look(&mut maker.guest, properties)?;
        let source = Some([left, top, right, bottom].map(Real::from_bits));
        ask(device, Kept::Bitmap(BitmapBrush { look, modes, bitmap: held.0, source }), out)
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}

/// ID2D1RenderTarget::CreateLayer。
pub struct CreateLayer;

impl Operation for CreateLayer {
    type Args = (ComObject, Va, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 描画先でない。NULL の出力先は物を作ってから書いて access violation
    /// - 後: 大きさ (NULL なら 0 と 0) を持つレイヤーを頼む @test(sake_d2d1_core::made::tests::layers_keep_their_size) @test(sake::guests d2dlayer::the_default_host_matches_windows)
    fn start(mut maker: Maker<'_>, (this, size, out): Self::Args) -> Made {
        let device = device(&maker, this)?;
        let size = if size.get() == 0 { [0; 2] } else { words::<2>(&mut maker.guest, size)? };
        ask(device, Kept::Layer(size.map(Real::from_bits)), out)
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}

/// ID2D1DeviceContext::CreateCommandList。
pub struct CreateCommandList;

impl Operation for CreateCommandList {
    type Args = (ComObject, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 描画先でない。NULL の出力先は物を作ってから書いて access violation
    /// - 後: 空の記録を頼む @test(sake_d2d1_core::made::tests::lists::command_lists_start_empty) @test(sake::guests d2dlist::the_default_host_matches_windows)
    fn start(maker: Maker<'_>, (this, out): Self::Args) -> Made {
        let device = device(&maker, this)?;
        ask(device, Kept::List, out)
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}

/// ID2D1DeviceContext::CreateEffect。
pub struct CreateEffect;

impl Operation for CreateEffect {
    type Args = (ComObject, Va, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の CLSID か出力先か、測っていないエフェクト
    /// - 後: 作ったときの値のエフェクトを頼む @test(sake_d2d1_core::made::tests::lists::effects_start_with_their_values) @test(sake::guests d2deffect::the_default_host_matches_windows)
    fn start(mut maker: Maker<'_>, (this, clsid, out): Self::Args) -> Made {
        let device = device(&maker, this)?;
        given(&[clsid, out])?;
        let words = words::<4>(&mut maker.guest, clsid)?.map(u32::to_le_bytes);
        let mut id = [0; 16];
        for (held, byte) in id.iter_mut().zip(words.into_iter().flatten()) {
            *held = byte;
        }
        let effect = Effect::of(id).ok_or_else(|| refused(D2d1Case::UnmeasuredEffect))?;
        ask(device, Kept::Effect(effect), out)
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}
