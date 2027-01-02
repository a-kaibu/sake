//! 画像の付け外しと、付けた画像で決まること。

use super::{Asked, Attach, Attaching, COLOR, DEPTH, DEPTH_STENCIL, Framebuffer, Framebuffers, RENDERBUFFER, STENCIL, Status, Way, target};
use super::renderbuffer::Renderbuffer;
use crate::error::GlError;
use crate::frame::clear::Buffers;
use crate::image::PixelFormat;
use crate::names::Side;
use crate::shared::Shared;
use crate::texture::LEVELS;
use crate::texture::library::Key;

/// GL_TEXTURE_2D。
const TEXTURE_2D: u32 = 0x0de1;
/// GL_TEXTURE。
const TEXTURE: u32 = 0x1702;

/// テクスチャ `key` の段 `level` を付ける画像。段の外は [`GlError::InvalidValue`]。
fn texture_level(key: Key, name: u32, level: i32) -> Result<Attach, GlError> {
    let level = u32::try_from(level).ok().filter(|&level| crate::number::index(level) < LEVELS).ok_or(GlError::InvalidValue)?;
    Ok(Attach::Texture { key, name, level })
}

impl Framebuffers {
    /// 結んでいるフレームバッファーの所 `at.point` に、`image` の答えを付ける。名前が 0 なら外す。
    fn attach(&mut self, at: Attaching, image: impl FnOnce() -> Result<Attach, GlError>) -> Result<(), GlError> {
        let way = target(at.target)?;
        let held = self.current_mut(way).ok_or(GlError::InvalidOperation)?;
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
            texture_level(key, at.name, level)
        })
    }

    /// テクスチャの段 `level` を付ける (glFramebufferTexture)。1 次元と 2 次元のテクスチャを受ける。
    ///
    /// # 契約
    /// - 拒む: ウィンドウを結んでいれば [`GlError::InvalidOperation`]。知らない相手と所は [`GlError::InvalidEnum`]、無いテクスチャと段の外は
    ///   [`GlError::InvalidValue`]
    /// - 後: 名前が 0 なら段を見ずに外す @test(sake::guests gl2later::the_default_host_matches_windows)
    pub fn attach_whole(&mut self, shared: &Shared, at: Attaching, level: i32) -> Result<(), GlError> {
        self.attach(at, || {
            let key = shared.textures.find(at.name).ok_or(GlError::InvalidValue)?;
            texture_level(key, at.name, level)
        })
    }

    /// レンダーバッファーを付ける (glFramebufferRenderbuffer)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウを結んでいれば [`GlError::InvalidOperation`]。知らない相手と所は [`GlError::InvalidEnum`]、無いレンダーバッファーは
    ///   [`GlError::InvalidOperation`]、GL_DEPTH_STENCIL_ATTACHMENT への色のレンダーバッファーも [`GlError::InvalidOperation`]
    /// - 後: 名前が 0 なら外す @test(sake-gl framebuffer::tests::attachments_are_kept_at_their_points)
    pub fn attach_renderbuffer(&mut self, shared: &Shared, at: Attaching) -> Result<(), GlError> {
        self.attach(at, || match (at.kind == RENDERBUFFER, shared.renderbuffers.holds(at.name)) {
            (false, _) => Err(GlError::InvalidEnum),
            (true, false) => Err(GlError::InvalidOperation),
            (true, true) if at.point == DEPTH_STENCIL && shared.renderbuffers.get(at.name).is_some_and(Renderbuffer::colored) => Err(GlError::InvalidOperation),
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
        let way = target(word)?;
        let image = self.current(way).ok_or(GlError::InvalidOperation)?.at(point)?;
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
        let colorless = self.current(Way::Read).is_some_and(|held| held.status(shared) == Status::Complete && (!held.reads || held.color == Attach::Nothing));
        if colorless && !matches!(format, PixelFormat::DepthComponent | PixelFormat::StencilIndex) { Err(GlError::InvalidOperation) } else { Ok(()) }
    }

    /// 消したテクスチャ `names` を、結んでいるフレームバッファーから外す (glDeleteTextures)。
    ///
    /// # 契約
    /// - 後: 結んでいるものだけが変わる @test(sake-gl framebuffer::tests::deleted_images_leave_the_bound_one)
    pub fn forget_textures(&mut self, names: &[u32]) {
        self.drop_bound(|image| matches!(image, Attach::Texture { name, .. } if names.contains(&name)));
    }

    /// 消したレンダーバッファー `names` を、結んでいるフレームバッファーと結び先から外す (glDeleteRenderbuffers)。
    ///
    /// # 契約
    /// - 後: 結んでいるものだけが変わる @test(sake-gl framebuffer::tests::deleted_images_leave_the_bound_one)
    pub fn forget_renderbuffers(&mut self, names: &[u32]) {
        if names.contains(&self.renderbuffer) {
            self.renderbuffer = 0;
        }
        self.drop_bound(|image| matches!(image, Attach::Renderbuffer(name) if names.contains(&name)));
    }

    /// 両方の側に結んでいるフレームバッファーから、`gone` が真の画像を外す。
    fn drop_bound(&mut self, gone: impl Fn(Attach) -> bool) {
        for way in [Way::Draw, Way::Read] {
            if let Some(held) = self.current_mut(way) {
                held.drop_where(&gone);
            }
        }
    }

    /// 側 `way` の、付ける所 `point` に画像があるか。ウィンドウはいつもある。
    ///
    /// # 契約
    /// - 後: 知らない所は偽 @test(sake-gl framebuffer::tests::each_side_is_bound_apart)
    #[must_use]
    pub fn has_image(&self, way: Way, point: u32) -> bool {
        self.current(way).is_none_or(|held| matches!(held.at(point), Ok(Attach::Texture { .. } | Attach::Renderbuffer(_))))
    }

    /// glDrawBuffer と glReadBuffer の、フレームバッファーを結んでいるときの選び方。ウィンドウなら `None`。
    ///
    /// # 契約
    /// - 拒む: GL_NONE と GL_COLOR_ATTACHMENT0 の他の知っている面は [`GlError::InvalidOperation`]、知らない語は [`GlError::InvalidEnum`]。
    ///   ウィンドウで GL_COLOR_ATTACHMENT0 は [`GlError::InvalidOperation`] @test(sake-gl framebuffer::tests::buffers_of_a_frame_are_attachments)
    pub fn select(&mut self, word: u32, reading: bool) -> Option<Result<(), GlError>> {
        let Some(held) = self.current_mut(if reading { Way::Read } else { Way::Draw }) else { return (word == COLOR).then_some(Err(GlError::InvalidOperation)) };
        let chosen = match word {
            0 => false,
            COLOR => true,
            _ => return Some(Err(if Side::new(word).is_some() { GlError::InvalidOperation } else { GlError::InvalidEnum })),
        };
        *(if reading { &mut held.reads } else { &mut held.draws }) = chosen;
        Some(Ok(()))
    }

    /// glBlitFramebuffer の写す面 `chosen` から、読む側か描く側に画像の無い奥行きとステンシルを外す。
    ///
    /// # 契約
    /// - 後: 色はそのまま @test(sake-gl framebuffer::tests::each_side_is_bound_apart)
    #[must_use]
    pub fn blitted(&self, chosen: Buffers) -> Buffers {
        let held = |point| self.has_image(Way::Read, point) && self.has_image(Way::Draw, point);
        Buffers { depth: chosen.depth && held(DEPTH), stencil: chosen.stencil && held(STENCIL), ..chosen }
    }
}
