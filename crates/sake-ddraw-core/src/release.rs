//! 参照を手放し、尽きたオブジェクトと子を後始末する。
//!
//! 実機は、版ごとのインターフェイスの参照を別々に数え、どの版の参照も尽きたときに本体を消す (guest/ddrefs.golden・guest/ddfaces.golden)。
//! 表の上の手はここで済ませ、ゲストの区画・ページ・画面の DC を返す手は、行う順に [`Free`] へ積んで呼んだ側へ渡す。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::step::Halt;

use crate::cases::DdrawCase;
use crate::device7::broken;
use crate::objects::{Kind, Object, Table};
use crate::sizes::{self, Refs};

pub mod calls;
mod owned;
mod surfaces;
#[cfg(test)]
mod tests;

/// 表の外へ返すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Free {
    /// インターフェイスの区画。
    Object(u32),
    /// ゲストのページ。
    Pages(u32),
    /// 画面の DC。
    ScreenDc(u32),
}

impl Table {
    /// インターフェイス `this` の参照を `count` 減らし、本体のどの版の参照も尽きたら本体を壊す。残りの数を返し、返すものを `freed` へ積む。
    ///
    /// # Errors
    ///
    /// DirectDraw のオブジェクトが無いか、持っている数より多く手放すなら扱わない使い方。連鎖の輪が壊れていれば内部の誤り。
    pub fn release(&mut self, this: ComObject, count: u32, freed: &mut Vec<Free>) -> Result<u32, Halt> {
        let at = self.counted(this.0);
        let object = self.objects.get_mut(&at).ok_or(broken("DirectDraw のオブジェクトが無い"))?;
        let refs = sizes::dropped(Refs(object.refs), count).ok_or(Halt::Refused(DdrawCase::ReleaseWithoutReference.into()))?;
        object.refs = refs;
        let core = self.core_of(at);
        if refs == 0 && self.spent(core) {
            self.destroy(core, freed)?;
        }
        Ok(refs)
    }

    /// 本体 `core` のどの版の参照も尽きたか。
    ///
    /// 実機: 連鎖の裏の面と、ミップマップやキューブマップの根でない面は、参照が尽きても先頭や根の面がある間は残る (ddflip.golden の
    /// release.back2 と kikizake ddflip、ddmips.golden)。
    fn spent(&self, core: u32) -> bool {
        let none = |at: u32| self.objects.get(&at).is_none_or(|object| object.refs == 0);
        let Some(object) = self.objects.get(&core) else { return false };
        let (faces, gamma) = match &object.kind {
            Kind::Device(device) => (device.faces.others(), None),
            Kind::Surface(surface) if surface.chain.is_part() => return false,
            Kind::Surface(surface) => (surface.faces.others(), surface.gamma.face),
            Kind::Texture { .. } | Kind::Gamma { .. } | Kind::DrawFace { .. } | Kind::SurfaceFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => return object.refs == 0,
        };
        object.refs == 0 && faces.into_iter().chain([gamma]).flatten().all(none)
    }

    /// 本体 `core` を消す。
    ///
    /// DirectDraw なら残る物も消え、面なら付けた物を手放し、連鎖の先頭なら裏の面も消え、画素のメモリは写しが残れば譲る。装置は描画先・
    /// テクスチャ・頂点バッファを手放す。付けた物を外してから表から消し、メモリと区画を返し、最後に作った DirectDraw の参照を手放す。
    fn destroy(&mut self, core: u32, freed: &mut Vec<Free>) -> Result<(), Halt> {
        if matches!(self.kind(core)?, Kind::Device(_)) {
            self.destroy_children(core, freed)?;
        }
        self.detach_all(core, freed)?;
        let removed = self.objects.remove(&core).ok_or(broken("DirectDraw のオブジェクトが無い"))?;
        freed.push(Free::Object(core));
        match removed.kind {
            Kind::Device(device) => {
                if let Some(dc) = device.screen_dc {
                    freed.push(Free::ScreenDc(dc));
                }
                for at in device.faces.others().into_iter().chain(device.d3d.all()).flatten() {
                    self.forget(at, freed);
                }
            }
            Kind::Surface(surface) => self.destroy_surface(core, *surface, freed)?,
            Kind::Palette(palette) => self.disown(palette.owner, freed)?,
            Kind::Clipper(clipper) => {
                if let Some(owner) = clipper.owner {
                    self.disown(owner, freed)?;
                }
            }
            Kind::Material(material) => {
                for at in material.faces.all().into_iter().flatten() {
                    self.forget(at, freed);
                }
            }
            Kind::Light(_) => {}
            Kind::Device7(device) => self.destroy_device(*device, freed)?,
            Kind::Viewport(viewport) => {
                for light in viewport.lights {
                    if let Some(Object { kind: Kind::Light(lamp), .. }) = self.objects.get_mut(&light) {
                        lamp.viewport = None;
                    }
                    self.release(ComObject(light), 1, freed)?;
                }
            }
            Kind::ExecuteBuffer(buffer) => freed.push(Free::Pages(buffer.memory)),
            Kind::VertexBuffer7(vertices) => {
                freed.push(Free::Pages(vertices.memory));
                self.disown(vertices.owner, freed)?;
            }
            Kind::DrawFace { .. } | Kind::SurfaceFace { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Direct3d { .. } | Kind::DeviceFace { .. } | Kind::MaterialFace { .. } => return Err(broken("本体でないものを消した")),
        }
        Ok(())
    }

    /// 本体と共に消えるインターフェイスを、表と区画から外す。
    fn forget(&mut self, at: u32, freed: &mut Vec<Free>) {
        self.objects.remove(&at);
        freed.push(Free::Object(at));
    }
}
