//! 本体の版ごとのインターフェイス: 初めに渡すときに区画を作り、覚える。

use sake_save::Save;
use sake_winapi::step::Halt;

use crate::device7::broken;
use crate::faces::{SurfaceVersion, TextureVersion};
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
}

impl Table {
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
                self.insert(at, Kind::SurfaceFace { core, version });
                // 面の版ごとのインターフェイスは自分の参照を数えるので、貸すまで 0。
                if let Some(object) = self.objects.get_mut(&at) {
                    object.refs = 0;
                }
                self.surface_mut(core)?.faces.add(version, at)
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
