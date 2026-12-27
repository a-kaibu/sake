//! 面の付け外しの関係と、付けられる面の形。

use super::*;

/// 付けた面との間柄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::ddraw) enum Role {
    /// 同じ種類の面の輪の次の面。
    Ring,
    /// 違う種類の面に付いた深度の面。
    Depth,
    /// 違う種類の、深度でない面。
    Apart,
}

/// 付いている面へのつなぎ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::ddraw) struct Link {
    /// 付いている面のインターフェイス。
    pub(in crate::ddraw) to: u32,
    /// 参照を持つか。
    pub(in crate::ddraw) counted: bool,
    /// 間柄。
    pub(in crate::ddraw) role: Role,
}

/// 面に付いている面。新しく付けた順。
#[derive(Debug, Default, Save)]
pub(crate) struct Links(Vec<Link>);

impl Links {
    /// 何も付いていない。
    pub(in crate::ddraw) const fn new() -> Self {
        Self(Vec::new())
    }

    /// 全てのつなぎ。
    pub(in crate::ddraw) fn all(&self) -> &[Link] {
        &self.0
    }

    /// 間柄が `role` の、一番新しいつなぎ。
    pub(in crate::ddraw) fn latest(&self, role: Role) -> Option<Link> {
        for link in &self.0 {
            if link.role == role {
                return Some(*link);
            }
        }
        None
    }

    /// 参照を持つつなぎの面。
    pub(in crate::ddraw) fn into_counted(self) -> Vec<u32> {
        let mut held = Vec::new();
        for link in self.0 {
            if link.counted {
                held.push(link.to);
            }
        }
        held
    }

    /// 新しいつなぎを足す。
    #[flux_rs::spec(fn(&mut Self, Link))]
    pub(in crate::ddraw) fn join(&mut self, link: Link) {
        self.0.insert(0, link);
    }

    /// `to` へのつなぎを外す。
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub(in crate::ddraw) fn part(&mut self, to: u32) {
        self.0.retain(|link| link.to != to);
    }
}

/// 付ける組を決める、面の種類と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ddraw) struct Shape {
    /// DDSCAPS_TEXTURE の面か。
    pub(in crate::ddraw) texture: bool,
    /// DDSCAPS_ZBUFFER の面か。
    pub(in crate::ddraw) depth: bool,
    /// 幅と高さ。
    pub(in crate::ddraw) size: (u32, u32),
}

impl Shape {
    /// 面 `surface` の種類と大きさ。
    pub(in crate::ddraw) const fn of(surface: &Surface) -> Self {
        Self { texture: surface.is(DDSCAPS_TEXTURE), depth: surface.is(DDSCAPS_ZBUFFER), size: (surface.plane.width(), surface.plane.height()) }
    }

    /// 面 `held` をこの面に付けたときの間柄。
    ///
    /// # 契約
    /// - 後: 種類が同じなら輪、違えば `held` が深度の面かどうか @kani(ddraw_attached_kinds)
    pub(in crate::ddraw) const fn role(self, held: Self) -> Role {
        match (self.texture == held.texture && self.depth == held.depth, held.depth) {
            (true, _) => Role::Ring,
            (false, true) => Role::Depth,
            (false, false) => Role::Apart,
        }
    }

    /// 版 `version` の AddAttachedSurface が、種類と大きさの上で、面 `held` をこの面に付けられるか。
    ///
    /// # 契約
    /// - 後: 大きさが同じか、片方だけがテクスチャ。IDirectDrawSurface7 はさらに、片方だけが深度の面 @kani(ddraw_attached_kinds) @test(sake::guests ddattach::the_default_host_matches_windows)
    pub(in crate::ddraw) const fn takes(self, held: Self, version: SurfaceVersion) -> bool {
        let fits = self.texture != held.texture || (self.size.0 == held.size.0 && self.size.1 == held.size.1);
        match version {
            SurfaceVersion::First | SurfaceVersion::Second | SurfaceVersion::Third | SurfaceVersion::Fourth => fits,
            SurfaceVersion::Seventh => fits && self.depth != held.depth,
        }
    }
}
