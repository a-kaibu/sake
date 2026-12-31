//! DirectDraw の本体の引き方と、本体への問い合わせ。

use crate::cases::DdrawCase;
use crate::faces::DrawVersion;
use crate::held::Device;
use crate::objects::{Kind, Table};
use sake_winapi::args::ComObject;
use sake_winapi::step::{Answer, Halt};

pub mod abilities;
pub mod calls;
pub mod mode;
#[cfg(test)]
mod tests;

/// IDirectDraw4・7::RestoreAllSurfaces。システムメモリとビデオメモリの面は、表示の形式が変わらない限り失われないので DD_OK。
///
/// # Errors
///
/// DirectDraw でなければ扱わない使い方。
pub fn restore_all_surfaces(state: crate::borrow::Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.table.directdraw(this.0)?;
    Ok(Answer::new(crate::codes::DD_OK))
}

impl Table {
    /// DirectDraw のインターフェイス `this` の本体。
    ///
    /// # Errors
    ///
    /// DirectDraw の本体でないか、Initialize の前なら扱わない使い方。Initialize の前に何を返すか測った方法は、
    /// [`Table::uninitialized`] で先に答える。
    pub fn directdraw(&self, this: u32) -> Result<&Device, Halt> {
        match self.kind(self.core_of(this))? {
            Kind::Device(device) if device.pending => Err(Halt::Refused(DdrawCase::Uninitialized.into())),
            Kind::Device(device) => Ok(device),
            Kind::Surface(_) | Kind::DrawFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::ExecuteBuffer(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::SurfaceFace { .. } => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
        }
    }

    /// [`Table::directdraw`] の書き換える形。
    ///
    /// # Errors
    ///
    /// DirectDraw の本体でないか、Initialize の前なら扱わない使い方。
    pub fn directdraw_mut(&mut self, this: u32) -> Result<&mut Device, Halt> {
        let core = self.core_of(this);
        match self.kind_mut(core)? {
            Kind::Device(device) if device.pending => Err(Halt::Refused(DdrawCase::Uninitialized.into())),
            Kind::Device(device) => Ok(device),
            Kind::Surface(_) | Kind::DrawFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::ExecuteBuffer(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::SurfaceFace { .. } => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
        }
    }

    /// DirectDraw のインターフェイス `this` の版。
    ///
    /// # Errors
    ///
    /// DirectDraw のインターフェイスでなければ扱わない使い方。
    pub fn draw_version(&self, this: u32) -> Result<DrawVersion, Halt> {
        match self.kind(this)? {
            Kind::Device(device) => Ok(device.faces.made()),
            Kind::DrawFace { core: _, version } => Ok(*version),
            Kind::Surface(_) | Kind::SurfaceFace { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
        }
    }

    /// CoCreateInstance で作って、Initialize をまだ呼んでいない DirectDraw かクリッパか。
    #[must_use]
    pub fn uninitialized(&self, this: u32) -> bool {
        match self.objects.get(&self.core_of(this)).map(|object| &object.kind) {
            Some(Kind::Device(device)) => device.pending,
            Some(Kind::Clipper(clipper)) => clipper.pending,
            Some(_) | None => false,
        }
    }
}
