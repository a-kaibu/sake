//! フレームバッファーが描ける形かの確かめ (glCheckFramebufferStatus)。

use sake_num::{Absent, OrAbsent as _};

use super::renderbuffer::{Holds, holds};
use super::{Attach, Framebuffer};
use crate::format::Depth;
use crate::number::index;
use crate::shared::Shared;
use crate::texture::level::Base;

/// 確かめた答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// 描ける。
    Complete,
    /// 付けた画像が使えない。
    IncompleteAttachment,
    /// 何も付けていない。
    MissingAttachment,
    /// 標本の数が違う。
    IncompleteMultisample,
}

impl Status {
    /// GL の語。
    ///
    /// # 契約
    /// - 後: GL_FRAMEBUFFER_ で始まる語 @test(sake-gl framebuffer::tests::status_words_are_the_gl_ones)
    #[must_use]
    pub const fn word(self) -> u32 {
        match self {
            Status::Complete => 0x8cd5,
            Status::IncompleteAttachment => 0x8cd6,
            Status::MissingAttachment => 0x8cd7,
            Status::IncompleteMultisample => 0x8d56,
        }
    }
}

/// 付けた画像の使う所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    /// 色。
    Color,
    /// 奥行き。
    Depth,
    /// ステンシル。
    Stencil,
}

/// 画像 `image` の画素ごとの標本の数。
fn samples_of(shared: &Shared, image: Attach) -> u32 {
    match image {
        Attach::Renderbuffer(name) => shared.renderbuffers.get(name).map(|held| held.samples).absent(Absent::NotFound, 0),
        Attach::Nothing | Attach::Texture { .. } => 0,
    }
}

/// 画像 `image` を所 `role` に使えるときの大きさ。
pub(super) fn size(shared: &Shared, image: Attach, role: Role) -> Option<[u32; 2]> {
    let [width, height] = match image {
        Attach::Nothing => return None,
        Attach::Renderbuffer(name) => {
            let held = shared.renderbuffers.get(name)?;
            let kind = holds(held.internal).ok()?;
            let fits = match role {
                Role::Color => kind.color != [0; 4],
                Role::Depth => kind.depth > 0,
                Role::Stencil => kind.stencil > 0,
            };
            fits.then_some([held.width, held.height])?
        }
        Attach::Texture { key, level, .. } => {
            let looks = shared.textures.get(key)?.level(index(level))?.looks();
            let colored = matches!(looks.internal.base, Base::Rgb | Base::Rgba);
            (role == Role::Color && colored && looks.border == 0).then_some([looks.width, looks.height])?
        }
    };
    (width > 0 && height > 0).then_some([width, height])
}

impl Framebuffer {
    /// glGetIntegerv の GL_RED_BITS から GL_STENCIL_BITS までの値 (付けた画像のビット数) と、標本の数。
    ///
    /// # 契約
    /// - 拒む: 他の名前は `None`
    /// - 後: 付けていない所は 0。テクスチャの色は 8 @test(sake-gl framebuffer::tests::bits_are_those_of_the_images)
    #[must_use]
    pub fn bits(&self, shared: &Shared, name: u32) -> Option<u32> {
        let held = |image: Attach| match image {
            Attach::Renderbuffer(name) => shared.renderbuffers.get(name).and_then(|held| holds(held.internal).ok()),
            Attach::Texture { .. } => Some(Holds { color: [8; 4], depth: 0, stencil: 0 }),
            Attach::Nothing => None,
        };
        let none = Holds { color: [0; 4], depth: 0, stencil: 0 };
        let [color, depth, stencil] = [self.color, self.depth, self.stencil].map(|image| held(image).absent(Absent::Unset, none));
        let [red, green, blue, alpha] = color.color;
        let bits = match name {
            // GL_SAMPLE_BUFFERS と GL_SAMPLES。
            0x80a8 => return Some(u32::from(self.samples(shared) > 0)),
            0x80a9 => return Some(self.samples(shared)),
            0x0d52 => red,
            0x0d53 => green,
            0x0d54 => blue,
            0x0d55 => alpha,
            0x0d56 => depth.depth,
            0x0d57 => stencil.stencil,
            _ => return None,
        };
        Some(u32::from(bits))
    }

    /// 付けた画像の所と使い道。
    pub(super) const fn attachments(&self) -> [(Attach, Role); 3] {
        [(self.color, Role::Color), (self.depth, Role::Depth), (self.stencil, Role::Stencil)]
    }

    /// 描ける形か。
    ///
    /// # 契約
    /// - 後: 付けたものが無ければ欠け、使えないものがあれば不完全、他は描ける (大きさが違ってもよい) @test(sake-gl framebuffer::tests::status_follows_the_attached_images) @test(sake::guests gl2frame::the_default_host_matches_windows)
    #[must_use]
    pub fn status(&self, shared: &Shared) -> Status {
        let (mut attached, mut usable) = (false, true);
        for (image, role) in self.attachments() {
            if image != Attach::Nothing {
                attached = true;
                usable &= size(shared, image, role).is_some();
            }
        }
        match (attached, usable) {
            (false, _) => Status::MissingAttachment,
            (true, true) if self.mixed(shared) => Status::IncompleteMultisample,
            (true, true) => Status::Complete,
            (true, false) => Status::IncompleteAttachment,
        }
    }

    /// 付けた画像の標本の数が違うか。
    fn mixed(&self, shared: &Shared) -> bool {
        let mut first = None;
        for (image, _) in self.attachments() {
            if image != Attach::Nothing && *first.get_or_insert(samples_of(shared, image)) != samples_of(shared, image) {
                return true;
            }
        }
        false
    }

    /// 画素ごとの標本の数 (0 は一つだけ)。描ける形の付けた画像は同じ数。
    ///
    /// # 契約
    /// - 後: 付けたレンダーバッファーの数。テクスチャと付けていないものは 0 @test(sake::guests gl2msaa::the_default_host_matches_windows)
    #[must_use]
    pub fn samples(&self, shared: &Shared) -> u32 {
        let mut most = 0;
        for (image, _) in self.attachments() {
            most = most.max(samples_of(shared, image));
        }
        most
    }

    /// 奥行きの面の持ち方。ドライバーは正規化した整数で持つ。
    ///
    /// # 契約
    /// - 後: 付けたレンダーバッファーが 16 ビットなら 16 ビット、他は 24 ビット @test(sake::guests gl2depthbits::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn depth_kind(&self, shared: &Shared) -> Depth {
        match self.depth {
            Attach::Renderbuffer(name) if shared.renderbuffers.get(name).is_some_and(|held| held.internal == 0x81a5) => Depth::Unorm16,
            Attach::Renderbuffer(_) | Attach::Nothing | Attach::Texture { .. } => Depth::Unorm24,
        }
    }

    /// 描ける範囲: 付けた画像の重なる大きさ。
    ///
    /// # 契約
    /// - 後: 使える画像の幅と高さの最も小さいもの。無ければ 0 @test(sake-gl framebuffer::tests::status_follows_the_attached_images)
    #[must_use]
    pub fn extent(&self, shared: &Shared) -> [u32; 2] {
        let mut least: Option<[u32; 2]> = None;
        for (image, role) in self.attachments() {
            if let Some([wide, high]) = size(shared, image, role) {
                least = Some(match least {
                    Some([width, height]) => [width.min(wide), height.min(high)],
                    None => [wide, high],
                });
            }
        }
        least.absent(Absent::Empty, [0, 0])
    }
}
