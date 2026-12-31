//! 本体の版ごとのインターフェイス: 初めに渡すときに区画を作り、覚える。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::step::Halt;

use crate::cases::DdrawCase;
use crate::device7::broken;
use crate::devices::DeviceFace;
use crate::faces::{Direct3dVersion, DrawVersion, SurfaceVersion, TextureVersion};
use crate::held::Device;
use crate::objects::{Kind, Table};
use crate::view::MaterialVersion;

/// 本体 `core` の、ある版のインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Face {
    /// 面の IDirectDrawSurface。
    Surface {
        /// 面の本体。
        core: u32,
        /// 版。
        version: SurfaceVersion,
    },
    /// 面の IDirect3DTexture。
    Texture {
        /// 面の本体。
        core: u32,
        /// 版。
        version: TextureVersion,
    },
    /// 材料の IDirect3DMaterial。
    Material {
        /// 材料の本体。
        core: u32,
        /// 版。
        version: MaterialVersion,
    },
    /// 面の IDirectDrawGammaControl。
    Gamma {
        /// 面の本体。
        core: u32,
    },
    /// Direct3D 6 までの装置の、作った版でないインターフェイス。参照は本体が数える。
    Device {
        /// 装置の本体。
        core: u32,
        /// インターフェイス。
        face: DeviceFace,
    },
    /// DirectDraw の IDirectDraw。
    Draw {
        /// DirectDraw の本体。
        core: u32,
        /// 版。
        version: DrawVersion,
    },
    /// DirectDraw の IDirect3D。参照はいつも、初めに作らせたインターフェイスが数える。
    Direct3d {
        /// 作らせる DirectDraw のインターフェイス。
        draw: u32,
        /// 版。
        version: Direct3dVersion,
    },
}

impl Table {
    /// 自分の参照を数える版ごとのインターフェイスは、貸すまで参照が 0。
    fn insert_unlent(&mut self, at: u32, kind: Kind) {
        self.insert(at, kind);
        if let Some(object) = self.objects.get_mut(&at) {
            object.refs = 0;
        }
    }

    /// インターフェイス `this` の DirectDraw の本体。Initialize の前でもよい。
    pub(super) fn draw_body(&self, this: u32) -> Result<&Device, Halt> {
        match self.kind(self.core_of(this))? {
            Kind::Device(device) => Ok(device),
            Kind::Surface(_) | Kind::DrawFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::ExecuteBuffer(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::SurfaceFace { .. } => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
        }
    }

    /// インターフェイス `this` の DirectDraw の協調レベルが排他か。
    ///
    /// # Errors
    ///
    /// DirectDraw でなければ扱わない使い方。
    pub(crate) fn exclusive(&self, this: u32) -> Result<bool, Halt> {
        Ok(self.draw_body(this)?.exclusive)
    }

    fn draw_body_mut(&mut self, this: u32) -> Result<&mut Device, Halt> {
        let core = self.core_of(this);
        match self.kind_mut(core)? {
            Kind::Device(device) => Ok(device),
            Kind::Surface(_) | Kind::DrawFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::ExecuteBuffer(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::SurfaceFace { .. } => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
        }
    }

    /// もう作った `face` の番地。
    ///
    /// # Errors
    ///
    /// 本体が面や材料でなければ扱わない使い方。
    pub(crate) fn known_face(&self, face: Face) -> Result<Option<u32>, Halt> {
        Ok(match face {
            Face::Surface { core, version } => self.surface(core)?.faces.find(core, version),
            Face::Texture { core, version } => self.surface(core)?.textures.find(version),
            Face::Material { core, version } => {
                let material = self.material(core)?;
                if version == material.version { Some(core) } else { material.faces.find(version) }
            }
            Face::Gamma { core } => self.surface(core)?.gamma.face,
            Face::Device { core, face } => self.early(core)?.faces.find(face),
            Face::Draw { core, version } => self.draw_body(core)?.faces.find(core, version),
            Face::Direct3d { draw, version } => self.draw_body(draw)?.d3d.find(version),
        })
    }

    /// 区画 `at` を `face` として覚える。
    ///
    /// # Errors
    ///
    /// 本体が面や材料でなければ扱わない使い方。覚える場所が無いのは内部の誤り。
    pub(crate) fn add_face(&mut self, face: Face, at: u32) -> Result<(), Halt> {
        let added = match face {
            Face::Surface { core, version } => {
                self.insert_unlent(at, Kind::SurfaceFace { core, version });
                self.surface_mut(core)?.faces.add(version, at)
            }
            Face::Gamma { core } => {
                self.insert_unlent(at, Kind::Gamma { core });
                self.surface_mut(core)?.gamma.face = Some(at);
                true
            }
            Face::Device { core, face } => {
                self.insert(at, Kind::DeviceFace { core });
                self.early_mut(core)?.faces.add(face, at)
            }
            Face::Draw { core, version } => {
                self.insert_unlent(at, Kind::DrawFace { core, version });
                self.draw_body_mut(core)?.faces.add(version, at)
            }
            Face::Direct3d { draw, version } => {
                // 実機: どの版の IDirect3D も一つの物で、初めに作らせた DirectDraw のインターフェイスがまとめて数える (guest/d3d6make.golden)。
                let [first, ..] = self.draw_body(draw)?.d3d.all();
                let owner = first.map(|known| self.counted(known)).absent(Absent::Unset, draw);
                self.insert_unlent(at, Kind::Direct3d { owner, version });
                self.draw_body_mut(draw)?.d3d.add(version, at)
            }
            Face::Texture { core, version } => {
                self.insert(at, Kind::Texture { core });
                self.surface_mut(core)?.textures.add(version, at)
            }
            Face::Material { core, version } => {
                self.insert(at, Kind::MaterialFace { core });
                match self.kind_mut(core)? {
                    Kind::Material(material) => material.faces.add(version, at),
                    Kind::Device(_) | Kind::DrawFace { .. } | Kind::Surface(_) | Kind::SurfaceFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::ExecuteBuffer(_) | Kind::Light(_) | Kind::MaterialFace { .. } => false,
                }
            }
        };
        if added { Ok(()) } else { Err(broken("一つの本体の版が多すぎる")) }
    }
}
