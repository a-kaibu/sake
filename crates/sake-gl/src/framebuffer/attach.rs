//! 画像の付け外しと、付けた画像で決まること。

use super::{Asked, Attach, Attaching, COLOR, Framebuffer, Framebuffers, RENDERBUFFER, Status, target};
use crate::error::GlError;
use crate::image::PixelFormat;
use crate::names::Side;
use crate::shared::Shared;
use crate::texture::LEVELS;

/// GL_TEXTURE_2D。
const TEXTURE_2D: u32 = 0x0de1;
/// GL_TEXTURE。
const TEXTURE: u32 = 0x1702;

impl Framebuffers {
    /// 結んでいるフレームバッファーの所 `at.point` に、`image` の答えを付ける。名前が 0 なら外す。
    fn attach(&mut self, at: Attaching, image: impl FnOnce() -> Result<Attach, GlError>) -> Result<(), GlError> {
        target(at.target)?;
        let held = self.current_mut().ok_or(GlError::InvalidOperation)?;
        // 知らない所は、画像を調べる前に拒む。
        let mut probe = Framebuffer::START;
        probe.put(at.point, Attach::Nothing)?;
        let image = if at.name == 0 { Attach::Nothing } else { image()? };
        held.put(at.point, image)
    }

    /// テクスチャの段を付ける (glFramebufferTexture2D)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウを結んでいれば [`GlError::InvalidOperation`]。知らない相手と所と面は [`GlError::InvalidEnum`]、無いテクスチャと
    ///   種類の違うテクスチャは [`GlError::InvalidOperation`]、段の外は [`GlError::InvalidValue`]
    /// - 後: 名前が 0 なら外す @test(sake-gl framebuffer::tests::attachments_are_kept_at_their_points) @test(sake::guests gl2frame::the_default_host_matches_windows)
    pub fn attach_texture(&mut self, shared: &Shared, at: Attaching, level: i32) -> Result<(), GlError> {
        self.attach(at, || {
            if at.kind != TEXTURE_2D {
                return Err(GlError::InvalidEnum);
            }
            let key = shared.textures.find(at.name).ok_or(GlError::InvalidOperation)?;
            if shared.textures.get(key).is_none_or(|object| object.target.word() != at.kind) {
                return Err(GlError::InvalidOperation);
            }
            let level = u32::try_from(level).ok().filter(|&level| crate::number::index(level) < LEVELS).ok_or(GlError::InvalidValue)?;
            Ok(Attach::Texture { key, name: at.name, level })
        })
    }

    /// レンダーバッファーを付ける (glFramebufferRenderbuffer)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウを結んでいれば [`GlError::InvalidOperation`]。知らない相手と所は [`GlError::InvalidEnum`]、無いレンダーバッファーは
    ///   [`GlError::InvalidOperation`]
    /// - 後: 名前が 0 なら外す @test(sake-gl framebuffer::tests::attachments_are_kept_at_their_points)
    pub fn attach_renderbuffer(&mut self, shared: &Shared, at: Attaching) -> Result<(), GlError> {
        self.attach(at, || match (at.kind == RENDERBUFFER, shared.renderbuffers.holds(at.name)) {
            (false, _) => Err(GlError::InvalidEnum),
            (true, false) => Err(GlError::InvalidOperation),
            (true, true) => Ok(Attach::Renderbuffer(at.name)),
        })
    }

    /// 付けた画像の問い合わせ (glGetFramebufferAttachmentParameteriv)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウを結んでいれば [`GlError::InvalidOperation`]。知らない名前は [`GlError::InvalidEnum`]、付けていない所の種類と
    ///   名前の他は [`GlError::InvalidOperation`]
    /// - 後: 種類は GL_NONE か GL_TEXTURE か GL_RENDERBUFFER @test(sake-gl framebuffer::tests::attachments_are_kept_at_their_points)
    pub fn parameter(&self, Asked { target: word, point, pname }: Asked) -> Result<u32, GlError> {
        target(word)?;
        let image = self.current().ok_or(GlError::InvalidOperation)?.at(point)?;
        match (pname, image) {
            (0x8cd0 | 0x8cd1, Attach::Nothing) | (0x8cd3 | 0x8cd4, Attach::Texture { .. }) => Ok(0),
            (0x8cd0, Attach::Texture { .. }) => Ok(TEXTURE),
            (0x8cd0, Attach::Renderbuffer(_)) => Ok(RENDERBUFFER),
            (0x8cd1, Attach::Texture { name, .. } | Attach::Renderbuffer(name)) => Ok(name),
            (0x8cd2, Attach::Texture { level, .. }) => Ok(level),
            (0x8cd2..=0x8cd4, _) => Err(GlError::InvalidOperation),
            _ => Err(GlError::InvalidEnum),
        }
    }

    /// 色を読むとき (glReadPixels)、読む面があるか。
    ///
    /// # 契約
    /// - 拒む: 描ける形で、読む面を選んでいない (GL_NONE) か色の無いフレームバッファーの色は [`GlError::InvalidOperation`]
    /// - 後: ウィンドウと、奥行きとステンシルはいつも読める @test(sake-gl framebuffer::tests::buffers_of_a_frame_are_attachments)
    pub fn readable(&self, shared: &Shared, format: PixelFormat) -> Result<(), GlError> {
        let colorless = self.current().is_some_and(|held| held.status(shared) == Status::Complete && (!held.reads || held.color == Attach::Nothing));
        if colorless && !matches!(format, PixelFormat::DepthComponent | PixelFormat::StencilIndex) { Err(GlError::InvalidOperation) } else { Ok(()) }
    }

    /// 消したテクスチャ `names` を、結んでいるフレームバッファーから外す (glDeleteTextures)。
    ///
    /// # 契約
    /// - 後: 結んでいるものだけが変わる @test(sake-gl framebuffer::tests::deleted_images_leave_the_bound_one)
    pub fn forget_textures(&mut self, names: &[u32]) {
        if let Some(held) = self.current_mut() {
            held.drop_where(|image| matches!(image, Attach::Texture { name, .. } if names.contains(&name)));
        }
    }

    /// 消したレンダーバッファー `names` を、結んでいるフレームバッファーと結び先から外す (glDeleteRenderbuffers)。
    ///
    /// # 契約
    /// - 後: 結んでいるものだけが変わる @test(sake-gl framebuffer::tests::deleted_images_leave_the_bound_one)
    pub fn forget_renderbuffers(&mut self, names: &[u32]) {
        if names.contains(&self.renderbuffer) {
            self.renderbuffer = 0;
        }
        if let Some(held) = self.current_mut() {
            held.drop_where(|image| matches!(image, Attach::Renderbuffer(name) if names.contains(&name)));
        }
    }

    /// glDrawBuffer と glReadBuffer の、フレームバッファーを結んでいるときの選び方。ウィンドウなら `None`。
    ///
    /// # 契約
    /// - 拒む: GL_NONE と GL_COLOR_ATTACHMENT0 の他の知っている面は [`GlError::InvalidOperation`]、知らない語は [`GlError::InvalidEnum`]。
    ///   ウィンドウで GL_COLOR_ATTACHMENT0 は [`GlError::InvalidOperation`] @test(sake-gl framebuffer::tests::buffers_of_a_frame_are_attachments)
    pub fn select(&mut self, word: u32, reading: bool) -> Option<Result<(), GlError>> {
        let Some(held) = self.current_mut() else { return (word == COLOR).then_some(Err(GlError::InvalidOperation)) };
        let chosen = match word {
            0 => false,
            COLOR => true,
            _ => return Some(Err(if Side::new(word).is_some() { GlError::InvalidOperation } else { GlError::InvalidEnum })),
        };
        *(if reading { &mut held.reads } else { &mut held.draws }) = chosen;
        Some(Ok(()))
    }
}
