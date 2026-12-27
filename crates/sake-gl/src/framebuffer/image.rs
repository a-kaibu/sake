//! フレームバッファーと、その所に付ける画像。

use sake_save::Save;

use super::{COLOR, DEPTH, DEPTH_STENCIL, STENCIL};
use crate::error::GlError;
use crate::texture::library::Key;

/// 付けた画像。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Attach {
    /// 無し。
    #[default]
    Nothing,
    /// テクスチャの段。
    Texture {
        /// 付けたときのテクスチャ。
        key: Key,
        /// 名前。
        name: u32,
        /// 段。
        level: u32,
    },
    /// レンダーバッファー。
    Renderbuffer(u32),
}

/// 一つのフレームバッファー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Framebuffer {
    /// 色。
    pub color: Attach,
    /// 奥行き。
    pub depth: Attach,
    /// ステンシル。
    pub stencil: Attach,
    /// glDrawBuffer が色を選んでいるか (GL_NONE なら偽)。
    pub draws: bool,
    /// glReadBuffer が色を選んでいるか。
    pub reads: bool,
}

impl Framebuffer {
    /// 作ったばかりのもの。
    pub const START: Framebuffer = Framebuffer { color: Attach::Nothing, depth: Attach::Nothing, stencil: Attach::Nothing, draws: true, reads: true };

    /// 付ける所 `point` の画像。
    ///
    /// # 契約
    /// - 拒む: 知らない所は [`GlError::InvalidEnum`]。GL_DEPTH_STENCIL_ATTACHMENT は奥行きとステンシルが違えば [`GlError::InvalidOperation`]
    /// - 後: その所の画像 @test(sake-gl framebuffer::tests::attachments_are_kept_at_their_points)
    pub(super) fn at(&self, point: u32) -> Result<Attach, GlError> {
        match point {
            COLOR => Ok(self.color),
            DEPTH => Ok(self.depth),
            STENCIL => Ok(self.stencil),
            DEPTH_STENCIL if self.depth == self.stencil => Ok(self.depth),
            DEPTH_STENCIL => Err(GlError::InvalidOperation),
            _ => Err(GlError::InvalidEnum),
        }
    }

    /// 付ける所 `point` に `image` を付ける。
    ///
    /// # 契約
    /// - 拒む: 知らない所は [`GlError::InvalidEnum`]
    /// - 後: その所だけが `image`。GL_DEPTH_STENCIL_ATTACHMENT は二つとも @test(sake-gl framebuffer::tests::attachments_are_kept_at_their_points)
    pub(super) const fn put(&mut self, point: u32, image: Attach) -> Result<(), GlError> {
        match point {
            COLOR => self.color = image,
            DEPTH => self.depth = image,
            STENCIL => self.stencil = image,
            DEPTH_STENCIL => (self.depth, self.stencil) = (image, image),
            _ => return Err(GlError::InvalidEnum),
        }
        Ok(())
    }

    /// `gone` が真の画像を外す。
    pub(super) fn drop_where(&mut self, gone: impl Fn(Attach) -> bool) {
        for held in [&mut self.color, &mut self.depth, &mut self.stencil] {
            if gone(*held) {
                *held = Attach::Nothing;
            }
        }
    }
}
