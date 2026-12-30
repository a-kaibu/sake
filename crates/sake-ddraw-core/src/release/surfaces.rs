//! 面の後始末と、面に付いた面の取り外し。

use sake_winapi::args::ComObject;
use sake_winapi::step::Halt;

use super::Free;
use crate::attach::{Link, Role};
use crate::cases::DdrawCase;
use crate::device7::broken;
use crate::objects::{Kind, Object, Table};
use crate::planes::{Backing, Chain};
use crate::surface::Surface;

impl Table {
    /// 面 `this` に付けた面へのつなぎのうち、参照を持つ、一番新しいもの。
    fn counted_link(&self, this: u32) -> Option<Link> {
        let Some(Object { kind: Kind::Surface(surface), .. }) = self.objects.get(&this) else { return None };
        surface.links.all().iter().find(|link| link.counted).copied()
    }

    /// 面 `this` に付けた色表・クリッパ・面を外して、参照を手放す。
    pub(super) fn detach_all(&mut self, this: u32, freed: &mut Vec<Free>) -> Result<(), Halt> {
        let Some(Object { kind: Kind::Surface(surface), .. }) = self.objects.get_mut(&this) else { return Ok(()) };
        let attached = [surface.palette.take(), surface.clipper.take()];
        for held in attached.into_iter().flatten() {
            self.release(ComObject(held), 1, freed)?;
        }
        // 輪の面を外すとその次の面が付くので、付いた面が無くなるまで外す。つなぎは一度に一つ減り、輪の長さで尽きる。
        while let Some(link) = self.counted_link(this) {
            self.unhook(ComObject(this), link, freed)?;
        }
        Ok(())
    }

    /// 面 `this` に付けた、参照を持つつなぎ `link` を外す。輪なら、外した面の次の面を `this` の次の面にする。つなぎ直してから、
    /// 外した面の参照を手放す。
    ///
    /// # Errors
    ///
    /// 面でないか、互いに参照を持つ二つの面の輪なら扱わない使い方。
    pub fn unhook(&mut self, this: ComObject, link: Link, freed: &mut Vec<Free>) -> Result<(), Halt> {
        let after = match link.role {
            Role::Ring => self.surface(link.to)?.links.latest(Role::Ring),
            Role::Depth | Role::Apart => None,
        };
        let closed = after.is_some_and(|next| self.core_of(next.to) == self.core_of(this.0));
        if closed && after.is_some_and(|next| next.counted) {
            return Err(Halt::Refused(DdrawCase::OtherAttachment.into()));
        }
        self.surface_mut(this.0)?.links.part(link.to);
        if let Some(next) = after {
            self.surface_mut(link.to)?.links.part(next.to);
            if !closed {
                // 実機: 参照の無いつなぎも、つなぎ直すと参照を持つ (ddattach.golden の two の最後の refs)。
                if !next.counted {
                    self.retain(ComObject(next.to), 1)?;
                }
                self.surface_mut(this.0)?.links.join(Link { counted: true, ..next });
            }
        }
        self.release(ComObject(link.to), 1, freed)?;
        Ok(())
    }

    /// 消える面 `gone` の画素のメモリ `pixels` と、作った DirectDraw と IDirect3D7 の参照を、同じ画素を見る写し (DuplicateSurface) の
    /// 一つに譲る。写しが残っていなければ偽。
    ///
    /// 実機: 写しを作っても DirectDraw の参照は増えず、元と写しの最後の一つが消えたときに減る (guest/ddrefs.golden の copy の行)。
    fn bequeath(&mut self, pixels: u32, gone: &Surface) -> bool {
        for object in self.objects.values_mut() {
            if let Kind::Surface(surface) = &mut object.kind
                && !surface.owns_backing
                && surface.backing.is_some_and(|backing| backing.pixels == pixels)
            {
                surface.owns_backing = true;
                surface.owner = gone.owner;
                surface.d3d7 = gone.d3d7;
                return true;
            }
        }
        false
    }

    /// 表から外した面 `surface` (番地は `core`) の後始末。
    pub(super) fn destroy_surface(&mut self, core: u32, surface: Surface, freed: &mut Vec<Free>) -> Result<(), Halt> {
        self.handles.forget(core);
        for face in surface.faces.others().into_iter().chain(surface.textures.all()).chain([surface.gamma.face]).flatten() {
            self.forget(face, freed);
        }
        if let Some(device) = surface.device {
            self.destroy(device, freed)?;
        }
        match &surface.chain {
            Chain::None | Chain::Back { .. } => {}
            // 先頭はもう表に無いので、裏の面だけをたどる。
            Chain::Front { next, backs: _ } => {
                let mut back = *next;
                while back != core {
                    let Chain::Back { next } = std::mem::replace(&mut self.surface_mut(back)?.chain, Chain::None) else { return Err(broken("連鎖の輪が壊れている")) };
                    self.destroy(back, freed)?;
                    back = next;
                }
            }
            Chain::Whole { parts } | Chain::Part { parts } => {
                for part in parts {
                    self.destroy(*part, freed)?;
                }
            }
        }
        let device = self.directdraw_mut(surface.owner.face)?;
        if device.primary == Some(core) {
            device.primary = None;
        }
        if let Some(Backing { pixels, reserved: _ }) = surface.backing
            && surface.owns_backing
        {
            if self.bequeath(pixels, &surface) {
                return Ok(());
            }
            freed.push(Free::Pages(pixels));
        }
        if let Some(d3d) = surface.d3d7 {
            self.release(ComObject(d3d), 1, freed)?;
        }
        self.disown(surface.owner, freed)
    }
}
