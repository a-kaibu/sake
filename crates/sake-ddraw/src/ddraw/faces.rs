//! 版ごとのインターフェイスの仮想関数の表。版の型と番地の記録は [`sake_ddraw_core::faces`]。

pub(crate) use sake_ddraw_core::faces::{Direct3dVersion, DrawVersion, Faces, Known, Maker, SurfaceVersion, TextureVersion};

use sake::end::End;
use sake::win::ole32::com::Interface;
use sake::win::state;

use super::vtables::{IDIRECT3D, IDIRECT3D2, IDIRECT3D3, IDIRECT3D7, IDIRECT3DTEXTURE, IDIRECT3DTEXTURE2, IDIRECTDRAW, IDIRECTDRAW2, IDIRECTDRAW4, IDIRECTDRAW7, IDIRECTDRAWSURFACE1, IDIRECTDRAWSURFACE2, IDIRECTDRAWSURFACE3, IDIRECTDRAWSURFACE4, IDIRECTDRAWSURFACE7};

/// 版の仮想関数の表。
pub(crate) trait Interfaced {
    /// 仮想関数の表。
    fn interface(self) -> &'static Interface;
}

impl Interfaced for SurfaceVersion {
    fn interface(self) -> &'static Interface {
        match self {
            Self::First => &IDIRECTDRAWSURFACE1,
            Self::Second => &IDIRECTDRAWSURFACE2,
            Self::Third => &IDIRECTDRAWSURFACE3,
            Self::Fourth => &IDIRECTDRAWSURFACE4,
            Self::Seventh => &IDIRECTDRAWSURFACE7,
        }
    }
}

impl Interfaced for DrawVersion {
    fn interface(self) -> &'static Interface {
        match self {
            Self::First => &IDIRECTDRAW,
            Self::Second => &IDIRECTDRAW2,
            Self::Fourth => &IDIRECTDRAW4,
            Self::Seventh => &IDIRECTDRAW7,
        }
    }
}

impl Interfaced for Direct3dVersion {
    fn interface(self) -> &'static Interface {
        match self {
            Self::First => &IDIRECT3D,
            Self::Second => &IDIRECT3D2,
            Self::Third => &IDIRECT3D3,
            Self::Seventh => &IDIRECT3D7,
        }
    }
}

impl Interfaced for TextureVersion {
    fn interface(self) -> &'static Interface {
        match self {
            Self::First => &IDIRECT3DTEXTURE,
            Self::Second => &IDIRECT3DTEXTURE2,
        }
    }
}

/// [`Known::add`] の答え。覚える場所が無いのは内部の不変条件の違反。
pub(crate) const fn kept(added: bool) -> Result<(), End> {
    if added { Ok(()) } else { Err(state("一つの本体の版が多すぎる")) }
}
