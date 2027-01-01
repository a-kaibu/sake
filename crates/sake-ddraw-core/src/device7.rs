//! IDirect3DDevice7 (と Direct3D 6 までの装置) の状態の引き当てと、状態だけを読み書きする関数。

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::DD_OK;
use crate::devices::Rasterizer;
use crate::tables::{HAL_DEVICE_CAPS, MMX_DEVICE_CAPS, RGB_CAPS};
use crate::held::{Device7, Early};
use crate::objects::{Kind, Table};
use sake_core::end::Broken;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

pub mod blocks;
pub mod clip;
pub mod matrices;
pub mod early;
pub mod shading;
pub mod state;
#[cfg(test)]
pub(crate) mod tests;

/// 測っていない仕組みの装置を断る。
fn other_hardware() -> Halt {
    Halt::Refused(DdrawCase::HardwareDevice.into())
}

/// 表の番号などの、あり得ない値。
pub(crate) const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 装置 `this` の欄 `field` の語を `out` へ写して DD_OK。
fn copy_out<const N: usize>(mut state: Surfaces<'_>, (this, out): (ComObject, Va), field: fn(&Device7) -> [u32; N]) -> Result<Answer, Halt> {
    let words = field(state.table.measured7(this.0)?);
    state.put_words(out, &words)?;
    Ok(Answer::new(DD_OK))
}

impl Table {
    /// `this` が Direct3D 6 までの装置の、作ったときに渡したものの他のインターフェイスなら、装置の本体。
    fn device_core(&self, this: u32) -> u32 {
        match self.objects.get(&this).map(|object| &object.kind) {
            Some(Kind::DeviceFace { core }) => *core,
            Some(_) | None => this,
        }
    }

    /// どの描く仕組みでも、IDirect3DDevice7 のオブジェクト。
    ///
    /// # Errors
    ///
    /// IDirect3DDevice7 でなければ扱わない使い方。
    pub fn any_device7(&self, this: u32) -> Result<&Device7, Halt> {
        match self.objects.get(&self.device_core(this)).map(|object| &object.kind) {
            Some(Kind::Device7(state)) => Ok(state),
            Some(_) => Err(Halt::Refused(DdrawCase::NotDirect3dDevice7.into())),
            None => Err(Halt::Refused(DdrawCase::NotDirectDrawObject.into())),
        }
    }

    /// [`Table::any_device7`] の書き換える形。
    ///
    /// # Errors
    ///
    /// IDirect3DDevice7 でなければ扱わない使い方。
    pub fn any_device7_mut(&mut self, this: u32) -> Result<&mut Device7, Halt> {
        let core = self.device_core(this);
        match self.objects.get_mut(&core).map(|object| &mut object.kind) {
            Some(Kind::Device7(state)) => Ok(state),
            Some(_) => Err(Halt::Refused(DdrawCase::NotDirect3dDevice7.into())),
            None => Err(Halt::Refused(DdrawCase::NotDirectDrawObject.into())),
        }
    }

    /// RGB Emulation の IDirect3DDevice7 のオブジェクト。HAL・T&L HAL で測った操作は [`Table::any_device7`] を使う。
    ///
    /// # Errors
    ///
    /// ソフトウェアで描く IDirect3DDevice7 でなければ扱わない使い方。
    pub fn device7(&self, this: u32) -> Result<&Device7, Halt> {
        let device = self.any_device7(this)?;
        if device.rasterizer.draws_in_software() { Ok(device) } else { Err(other_hardware()) }
    }

    /// [`Table::device7`] の書き換える形。
    ///
    /// # Errors
    ///
    /// ソフトウェアで描く IDirect3DDevice7 でなければ扱わない使い方。
    pub fn device7_mut(&mut self, this: u32) -> Result<&mut Device7, Halt> {
        let device = self.any_device7_mut(this)?;
        if device.rasterizer.draws_in_software() { Ok(device) } else { Err(other_hardware()) }
    }

    /// レンダーステートと DrawPrimitive を測った、RGB Emulation か MMX か HAL の IDirect3DDevice7。
    ///
    /// # Errors
    ///
    /// そのどれでもなければ扱わない使い方。
    pub fn measured7(&self, this: u32) -> Result<&Device7, Halt> {
        let device = self.any_device7(this)?;
        match device.rasterizer {
            Rasterizer::Rgb | Rasterizer::Mmx | Rasterizer::Hal | Rasterizer::Tnl => Ok(device),
            Rasterizer::Ramp => Err(other_hardware()),
        }
    }

    /// [`Table::measured7`] の書き換える形。
    ///
    /// # Errors
    ///
    /// その装置でなければ扱わない使い方。
    pub fn measured7_mut(&mut self, this: u32) -> Result<&mut Device7, Halt> {
        self.measured7(this)?;
        self.any_device7_mut(this)
    }

    /// Direct3D 6 までの装置だけが持つ状態。
    ///
    /// # Errors
    ///
    /// その装置でなければ扱わない使い方。
    pub fn early_mut(&mut self, this: u32) -> Result<&mut Early, Halt> {
        self.any_device7_mut(this)?.early.as_mut().ok_or(Halt::Refused(DdrawCase::OtherDirectDrawKind.into()))
    }
}

/// IDirect3DDevice7::GetCaps。D3DDEVICEDESC7 の 236 バイトを書く。RGB Emulation は列挙の値と同じ (d3d7rt.golden)、MMX Emulation (d3d7mmx.golden) と HAL はそれぞれの表。
///
/// # Errors
///
/// IDirect3DDevice7 でないか、値を測っていない装置か、書けない出力先なら扱わない使い方。
pub fn get_device_caps(mut state: Surfaces<'_>, (this, caps): (ComObject, Va)) -> Result<Answer, Halt> {
    let bytes = match state.table.any_device7(this.0)?.rasterizer {
        Rasterizer::Rgb => RGB_CAPS,
        Rasterizer::Mmx => MMX_DEVICE_CAPS.as_slice(),
        Rasterizer::Hal => HAL_DEVICE_CAPS.as_slice(),
        Rasterizer::Tnl | Rasterizer::Ramp => return Err(Halt::Refused(DdrawCase::HardwareDevice.into())),
    };
    state.put(caps, bytes)?;
    Ok(Answer::new(DD_OK))
}
