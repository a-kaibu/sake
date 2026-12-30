//! DirectDraw から作った物と装置の後始末。

use sake_winapi::args::ComObject;
use sake_winapi::step::Halt;

use super::Free;
use crate::devices::Edition;
use crate::held::Device7;
use crate::objects::{Kind, Object, Table};
use crate::planes::{Clipper, Owner, Palette};

/// 作った物の持ち主の DirectDraw のインターフェイス。
fn maker_of(kind: &Kind) -> Option<u32> {
    match kind {
        Kind::Palette(Palette { owner, .. }) | Kind::Clipper(Clipper { owner: Some(owner), .. }) => Some(owner.face),
        Kind::VertexBuffer7(vertices) => Some(vertices.owner.face),
        Kind::Surface(surface) => Some(surface.owner.face),
        Kind::Device7(device7) => Some(device7.owner.face),
        Kind::Viewport(viewport) => Some(viewport.owner.face),
        Kind::Material(material) => Some(material.owner.face),
        Kind::Light(light) => Some(light.owner.face),
        Kind::Clipper(Clipper { owner: None, .. }) | Kind::Device(_) | Kind::DrawFace { .. } | Kind::SurfaceFace { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Direct3d { .. } | Kind::DeviceFace { .. } | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => None,
    }
}

impl Table {
    /// 本体 `core` の DirectDraw から作って、まだ残っている物の番地を、作った順 ([`Object::serial`]) に。
    #[must_use]
    pub fn children(&self, core: u32) -> Vec<u32> {
        let mut found = Vec::new();
        for (at, object) in &self.objects {
            if let Some(face) = maker_of(&object.kind) && self.core_of(face) == core {
                found.push((object.serial, *at));
            }
        }
        found.sort_unstable();
        found.into_iter().map(|(_, at)| at).collect()
    }

    /// DirectDraw の本体 `core` が消える前に、残る物を消す。付けた物を全て外してから消す。
    ///
    /// 残るのは、DirectDraw の参照を持たない、IDirectDraw・IDirectDraw2 から作った物である。
    pub(super) fn destroy_children(&mut self, core: u32, freed: &mut Vec<Free>) -> Result<(), Halt> {
        let mut held = Vec::new();
        for child in self.children(core) {
            if let Some(Object { kind: Kind::Surface(surface), .. }) = self.objects.get_mut(&child) {
                held.extend(std::mem::take(&mut surface.links).into_counted());
            }
        }
        for at in held {
            self.release(ComObject(at), 1, freed)?;
        }
        for child in self.children(core) {
            self.detach_all(child, freed)?;
        }
        // Direct3D 5・6 の装置は描画先の参照を持つので、面より先に消す。
        for child in self.children(core) {
            if let Some(Object { kind: Kind::Device7(device), .. }) = self.objects.get(&child)
                && matches!(device.early.as_ref().map(|early| early.edition), Some(Edition::Second | Edition::Third))
            {
                self.destroy(child, freed)?;
            }
        }
        for child in self.children(core) {
            // 先に消えた連鎖の先頭や根の面と一緒に消えた面は、もう無い。ほかの面と共に消える面は、その面が消す。
            match self.objects.get(&child).map(|object| &object.kind) {
                None => {}
                Some(Kind::Surface(surface)) if surface.chain.is_part() => {}
                Some(_) => self.destroy(child, freed)?,
            }
        }
        Ok(())
    }

    /// 表から外した装置の後始末。描画先 (Direct3D 2 の装置は参照を持たない)・テクスチャ・頂点バッファと、作った DirectDraw の参照を
    /// 手放し、渡したほかのインターフェイスを消す。
    pub(super) fn destroy_device(&mut self, device: Device7, freed: &mut Vec<Free>) -> Result<(), Halt> {
        let owns_target = !matches!(device.early.as_ref().map(|early| early.edition), Some(Edition::First { .. }));
        let target = owns_target.then_some(device.surface);
        for held in device.vertex_buffer.into_iter().chain(target).chain(device.textures.iter().map(|(_, texture)| *texture)) {
            self.release(ComObject(held), 1, freed)?;
        }
        if let Some(early) = device.early {
            for face in early.faces.all().into_iter().flatten() {
                self.forget(face, freed);
            }
            for view in &early.viewports {
                if let Some(Object { kind: Kind::Viewport(viewport), .. }) = self.objects.get_mut(view) {
                    viewport.device = None;
                }
            }
            // 選んだビューポートの参照は Direct3D 6 の装置だけが返す。Direct3D 5 の装置は持ったまま消える (guest/d3d6odd.golden の解放の後)。
            let chosen = early.current.filter(|_| early.edition == Edition::Third);
            for held in chosen.into_iter().chain(early.viewports) {
                self.release(ComObject(held), 1, freed)?;
            }
        }
        self.disown(device.owner, freed)
    }

    /// 作った物の持つ、作った DirectDraw の参照を手放す。
    pub(super) fn disown(&mut self, owner: Owner, freed: &mut Vec<Free>) -> Result<(), Halt> {
        if owner.refs > 0 {
            self.release(ComObject(owner.face), owner.refs, freed)?;
        }
        Ok(())
    }
}
