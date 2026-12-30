//! 面に付いている面の並び。

use crate::objects::{Kind, Table};
use crate::planes::Chain;
use crate::wire::Caps2;
use sake_winapi::step::Halt;

impl Table {
    /// 面 `this` に付いている面の本体。
    ///
    /// # Errors
    ///
    /// 面でなければ扱わない使い方。
    ///
    /// # 契約
    /// - 後: AddAttachedSurface で付けた面 (新しい順)、その後に、連鎖の次の面か、キューブマップのほかの面とミップマップの次の段 (作ったときの並び) @test(sake::guests ddrandom::the_default_host_matches_windows) @test(sake::guests ddattach::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
    pub fn attachments(&self, this: u32) -> Result<Vec<u32>, Halt> {
        let current = self.surface(this)?;
        let chain = match &current.chain {
            Chain::None => Vec::new(),
            Chain::Front { next, backs: _ } | Chain::Back { next } => vec![*next],
            Chain::Whole { parts } | Chain::Part { parts } => parts.clone(),
        };
        let mut attached: Vec<u32> = current.links.all().iter().map(|link| self.core_of(link.to)).collect();
        attached.extend(chain);
        Ok(attached)
    }

    /// [`Table::attachments`] の順で、求めた性質 `asked` の初めの面。
    pub(super) fn answering(&self, this: u32, asked: Caps2) -> Result<Option<u32>, Halt> {
        for at in self.attachments(this)? {
            if self.surface(at)?.caps.answers(asked) {
                return Ok(Some(at));
            }
        }
        Ok(None)
    }

    /// GetDC の DC `hdc` を開いている面の本体。
    #[must_use]
    pub fn surface_of_dc(&self, hdc: u32) -> Option<u32> {
        self.objects.iter().find_map(|(at, object)| match &object.kind {
            Kind::Surface(surface) if surface.dc.as_ref().is_some_and(|lent| lent.handle() == hdc) => Some(*at),
            Kind::Surface(_) | Kind::Device(_) | Kind::DrawFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::ExecuteBuffer(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::SurfaceFace { .. } => None,
        })
    }
}
