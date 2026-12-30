//! 色の並びと装置の文脈を作る方法。

use sake_winapi::args::{ComObject, DataLength, EnumNumber, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, Operation, Step};

use super::others::refuse;
use super::{Kept, Keeping, Made, Maker, Placed, ask, device, placed};
use crate::cases::D2d1Case;
use crate::drawing::{given, refused, words};
use crate::stops::{self, Asked, LINEAR_GAMMA, LegacyAsked, Rejected, described, legacy_acceptable};

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// D2DERR_UNSUPPORTED_OPERATION。
const UNSUPPORTED_OPERATION: u32 = 0x8899_000A;
/// 測った D2D1_DEVICE_CONTEXT_OPTIONS のビット。
const KNOWN_OPTIONS: u32 = 3;
/// 一つの色 (D2D1_GRADIENT_STOP) のバイト数。
const STOP_BYTES: u32 = 20;

/// 番地 `from` から `count` 個の色。
fn colors(guest: &mut Guest<'_>, from: Va, count: u32) -> Result<Vec<[u32; 5]>, Halt> {
    let mut found = Vec::new();
    let mut at = from.get();
    for _ in 0..count {
        found.push(words::<5>(guest, Va::new(at))?);
        at = at.wrapping_add(STOP_BYTES);
    }
    Ok(found)
}

/// ID2D1RenderTarget::CreateGradientStopCollection。
pub struct CreateStopCollection;

impl Operation for CreateStopCollection {
    type Args = (ComObject, Va, DataLength, EnumNumber, EnumNumber, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の並びか出力先
    /// - 後: 色が無いか、知らない混ぜ方か外の塗り方なら E_INVALIDARG で出力先に NULL。他は色を順のまま持つ並びを頼む @test(sake_d2d1_core::made::tests::stop_collections_are_checked) @test(sake::guests d2dbrush::the_default_host_matches_windows)
    fn start(mut maker: Maker<'_>, (this, from, count, gamma, extend, out): Self::Args) -> Made {
        let device = device(&maker, this)?;
        given(&[from, out])?;
        if !legacy_acceptable(LegacyAsked { count: count.0, gamma: gamma.0, extend: extend.0 }) {
            return refuse(maker.guest, out, E_INVALIDARG);
        }
        let stops = colors(&mut maker.guest, from, count.0)?;
        let made = stops::Made::Legacy { linear: gamma.0 == LINEAR_GAMMA };
        ask(device, Kept::Stops { stops, made, extend: extend.0 }, out)
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}

/// ID2D1DeviceContext::CreateGradientStopCollection の引数。
type ContextArgs = (ComObject, Va, DataLength, EnumNumber, EnumNumber, EnumNumber, EnumNumber, EnumNumber, Va);

/// ID2D1DeviceContext::CreateGradientStopCollection。
pub struct CreateContextStopCollection;

impl Operation for CreateContextStopCollection {
    type Args = ContextArgs;
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の並びか出力先
    /// - 後: [`described`] が受けない値は E_INVALIDARG か D2DERR_UNSUPPORTED_OPERATION で出力先に NULL。他は色と扱いを持つ並びを頼む @test(sake_d2d1_core::made::tests::stop_collections_are_checked) @test(sake::guests d2dcontext::the_default_host_matches_windows)
    fn start(mut maker: Maker<'_>, (this, from, count, pre, post, precision, extend, mode, out): ContextArgs) -> Made {
        let device = device(&maker, this)?;
        given(&[from, out])?;
        let held = match described(Asked { count: count.0, pre: pre.0, post: post.0, precision: precision.0, extend: extend.0, mode: mode.0 }) {
            Ok(held) => held,
            Err(Rejected::Argument) => return refuse(maker.guest, out, E_INVALIDARG),
            Err(Rejected::Precision) => return refuse(maker.guest, out, UNSUPPORTED_OPERATION),
        };
        let stops = colors(&mut maker.guest, from, count.0)?;
        ask(device, Kept::Stops { stops, made: stops::Made::Context(held), extend: extend.0 }, out)
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}

/// ID2D1Device::CreateDeviceContext。
pub struct CreateDeviceContext;

impl Operation for CreateDeviceContext {
    type Args = (ComObject, Flags, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 装置でないか、NULL の出力先か、測っていない選択肢
    /// - 後: 装置の文脈を頼む @test(sake_d2d1_core::made::tests::contexts_belong_to_the_device) @test(sake::guests d2ddevice::the_default_host_matches_windows)
    fn start(maker: Maker<'_>, (this, options, out): Self::Args) -> Made {
        let factory = maker.resources.device_factory(this.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
        given(&[out])?;
        if options.0 & !KNOWN_OPTIONS != 0 {
            return Err(refused(D2d1Case::UnmeasuredOptions));
        }
        Ok(Step::Ask(Keeping { device: this.0, kept: Kept::Context { factory } }, Placed { out: out.get() }))
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}
