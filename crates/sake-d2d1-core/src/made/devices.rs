//! 装置 (ID2D1Device) を作る方法。装置は元にした Direct3D 11 の装置の参照を持つ。

use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Placed, S_OK, Shaper};
use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::drawing::{given, put, refused, words};

#[cfg(test)]
mod tests;

/// 最後のスレッドの使い方 (D2D1_THREADING_MODE_MULTI_THREADED)。
const LAST_THREADING: u32 = 1;
/// 最後の調べる度合い (D2D1_DEBUG_LEVEL_INFORMATION)。
const LAST_LEVEL: u32 = 3;

/// 装置の記述 (D2D1_CREATION_PROPERTIES)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceProperties {
    /// スレッドの使い方。
    pub threading: u32,
    /// 調べる度合い。
    pub level: u32,
    /// 選択肢。
    pub options: u32,
}

impl From<[u32; 3]> for DeviceProperties {
    fn from([threading, level, options]: [u32; 3]) -> Self {
        Self { threading, level, options }
    }
}

/// この記述の装置を作れるか。
///
/// # 契約
/// - 後: スレッドの使い方が 0 か 1 で、度合いが 0 から 3 なら `true`。選択肢では変わらない @kani(d2d_device_properties) @test(sake_d2d1_core::made::devices::tests::options_do_not_matter) @test(sake::guests d2ddevice::the_default_host_matches_windows)
#[must_use]
pub const fn known_device(of: DeviceProperties) -> bool {
    of.threading <= LAST_THREADING && of.level <= LAST_LEVEL
}

/// IDXGIDevice `dxgi` を元にした装置を作る頼み。工場 `factory` が無ければ、装置だけが持つ新しい工場を作る。
/// 答えは装置のポインタで、D3D11_CREATE_DEVICE_BGRA_SUPPORT の無い装置は 0。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MakingDevice {
    /// 工場。
    pub factory: Option<u32>,
    /// IDXGIDevice。
    pub dxgi: u32,
}

impl Ask for MakingDevice {
    type Reply = u32;
}

type Making = Result<Step<MakingDevice, Placed>, Halt>;

/// 装置を頼む。
const fn making(factory: Option<u32>, dxgi: ComObject, out: Va) -> Making {
    Ok(Step::Ask(MakingDevice { factory, dxgi: dxgi.0 }, Placed { out: out.get() }))
}

/// 作った装置 `address` を書いて S_OK。作れなければ NULL を書いて E_INVALIDARG。
fn made(mut guest: Guest<'_>, next: Placed, address: u32) -> Making {
    put(&mut guest, Va::new(next.out), &[address])?;
    Ok(Step::Done(Answer::new(if address == 0 { E_INVALIDARG } else { S_OK })))
}

/// ID2D1Factory1::CreateDevice。
pub struct CreateDevice;

impl Operation for CreateDevice {
    type Args = (ComObject, ComObject, Va);
    type State<'a> = Shaper<'a>;
    type Ask = MakingDevice;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 工場でないか、NULL の装置か出力先
    /// - 後: 工場の装置を頼む。BGRA の旗の無い装置は E_INVALIDARG で NULL を書く @test(sake_d2d1_core::made::devices::tests::a_factory_asks_for_its_device) @test(sake::guests d2ddevice::the_default_host_matches_windows)
    fn start(shaper: Shaper<'_>, (this, dxgi, out): Self::Args) -> Making {
        if !shaper.factories.is_factory(this.0) {
            return Err(refused(D2d1Case::NotObject));
        }
        given(&[Va::new(dxgi.0), out])?;
        making(Some(this.0), dxgi, out)
    }

    fn resume(shaper: Shaper<'_>, next: Placed, address: u32) -> Making {
        made(shaper.guest, next, address)
    }
}

/// `HRESULT D2D1CreateDevice(IDXGIDevice *dxgi, const D2D1_CREATION_PROPERTIES *properties, ID2D1Device **device)`。
pub struct CreateDeviceAlone;

impl Operation for CreateDeviceAlone {
    type Args = (ComObject, Va, Va);
    type State<'a> = Shaper<'a>;
    type Ask = MakingDevice;
    type Next = Placed;

    /// # 契約
    /// - 拒む: NULL の装置か出力先
    /// - 後: 新しい工場の装置を頼む。知らない記述と、BGRA の旗の無い装置は E_INVALIDARG で NULL を書く @test(sake_d2d1_core::made::devices::tests::unknown_properties_make_nothing) @test(sake::guests d2ddevice::the_default_host_matches_windows)
    fn start(mut shaper: Shaper<'_>, (dxgi, properties, out): Self::Args) -> Making {
        given(&[Va::new(dxgi.0), out])?;
        if properties.get() != 0 && !known_device(words::<3>(&mut shaper.guest, properties)?.into()) {
            put(&mut shaper.guest, out, &[0])?;
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        making(None, dxgi, out)
    }

    fn resume(shaper: Shaper<'_>, next: Placed, address: u32) -> Making {
        made(shaper.guest, next, address)
    }
}
