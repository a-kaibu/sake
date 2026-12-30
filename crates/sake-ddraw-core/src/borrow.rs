//! 処理の関数が借りるものと、表の引き方。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, refuse_fault};

use crate::cases::DdrawCase;
use crate::faces::SurfaceVersion;
use crate::objects::{Kind, Table};
use crate::surface::Surface;

/// 面の関数が借りるもの: オブジェクトの表とゲストのメモリ。
pub struct Surfaces<'a> {
    /// オブジェクトの表。
    pub table: &'a mut Table,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

impl Surfaces<'_> {
    /// ゲストの `len` バイトを読む。
    ///
    /// # Errors
    ///
    /// 読めなければ扱わない使い方。
    pub fn read(&mut self, at: Va, len: usize) -> Result<Vec<u8>, Halt> {
        refuse_fault(self.guest.read_vec(at, len), DdrawCase::UnreadableArgs)
    }

    /// ゲストの語を読む。
    ///
    /// # Errors
    ///
    /// 読めなければ扱わない使い方。
    pub fn word(&mut self, at: Va) -> Result<u32, Halt> {
        refuse_fault(self.guest.read(at).map(u32::from_le_bytes), DdrawCase::UnreadableArgs)
    }

    /// ゲストへ書く。
    ///
    /// # Errors
    ///
    /// 書けなければ扱わない使い方。
    pub fn put(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        refuse_fault(self.guest.write(at, bytes), DdrawCase::UnwritableOut)
    }
}

impl Table {
    /// インターフェイス `this` の本体。本体を持たないオブジェクトは自ら。
    ///
    /// # 契約
    /// - 後: 版ごとのインターフェイスなら本体の番地、ほかは `this` @test(ddraw_lookups_lead_to_the_surface) @test(sake::guests ddfaces::the_default_host_matches_windows)
    #[must_use]
    pub fn core_of(&self, this: u32) -> u32 {
        match self.objects.get(&this).and_then(|object| object.kind.core()) {
            Some(core) => core,
            None => this,
        }
    }

    /// インターフェイス `this` の状態。
    ///
    /// # Errors
    ///
    /// DirectDraw のオブジェクトでなければ扱わない使い方。
    pub fn kind(&self, this: u32) -> Result<&Kind, Halt> {
        self.objects.get(&this).map(|object| &object.kind).ok_or(Halt::Refused(DdrawCase::NotDirectDrawObject.into()))
    }

    /// インターフェイス `this` の面。
    ///
    /// # Errors
    ///
    /// 面のインターフェイスでなければ扱わない使い方。
    pub fn surface(&self, this: u32) -> Result<&Surface, Halt> {
        match self.kind(self.core_of(this))? {
            Kind::Surface(surface) => Ok(surface),
            Kind::Device(_) | Kind::DrawFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::ExecuteBuffer(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::SurfaceFace { .. } => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
        }
    }

    /// [`Table::surface`] の書き換える形。
    ///
    /// # Errors
    ///
    /// 面のインターフェイスでなければ扱わない使い方。
    pub fn surface_mut(&mut self, this: u32) -> Result<&mut Surface, Halt> {
        let core = self.core_of(this);
        match self.objects.get_mut(&core).map(|object| &mut object.kind) {
            Some(Kind::Surface(surface)) => Ok(surface),
            Some(_) => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
            None => Err(Halt::Refused(DdrawCase::NotDirectDrawObject.into())),
        }
    }

    /// 面のインターフェイス `this` の版。
    ///
    /// # Errors
    ///
    /// 面のインターフェイスでなければ扱わない使い方。
    pub fn surface_version(&self, this: u32) -> Result<SurfaceVersion, Halt> {
        match self.kind(this)? {
            Kind::Surface(surface) => Ok(surface.faces.made()),
            Kind::SurfaceFace { core: _, version } => Ok(*version),
            Kind::Device(_) | Kind::DrawFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::ExecuteBuffer(_) | Kind::Light(_) | Kind::MaterialFace { .. } => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
        }
    }
}
