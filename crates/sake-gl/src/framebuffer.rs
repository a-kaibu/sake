//! フレームバッファー オブジェクト (GL_EXT_framebuffer_object と GL_ARB_framebuffer_object の GL_FRAMEBUFFER)。名前と付けた画像は
//! 文脈が持ち、レンダーバッファーは組で共にする (guest/gl2frame.golden、Windows の互換パック)。

pub mod calls;
mod attach;
mod image;
mod render;
pub mod renderbuffer;
mod status;
#[cfg(test)]
mod tests;

pub use image::{Attach, Framebuffer};
pub use render::{blank, render};
pub use status::Status;

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::error::GlError;
use crate::texture::library::run;

/// GL_FRAMEBUFFER。
pub const FRAMEBUFFER: u32 = 0x8d40;
/// GL_RENDERBUFFER。
pub const RENDERBUFFER: u32 = 0x8d41;
/// GL_COLOR_ATTACHMENT0。
pub const COLOR: u32 = 0x8ce0;
/// GL_DEPTH_ATTACHMENT。
const DEPTH: u32 = 0x8d00;
/// GL_STENCIL_ATTACHMENT。
const STENCIL: u32 = 0x8d20;
/// GL_DEPTH_STENCIL_ATTACHMENT。
const DEPTH_STENCIL: u32 = 0x821a;

/// 結ぶ相手と名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    /// 相手の語。
    pub target: u32,
    /// 名前。
    pub name: u32,
}

/// 付ける所と画像の指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attaching {
    /// 相手の語。
    pub target: u32,
    /// 付ける所の語。
    pub point: u32,
    /// 画像の種類の語 (textarget か renderbuffertarget)。
    pub kind: u32,
    /// 画像の名前。0 は外す。
    pub name: u32,
}

/// 付けた画像の問い合わせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 相手の語。
    pub target: u32,
    /// 付ける所の語。
    pub point: u32,
    /// 問う名前。
    pub pname: u32,
}

/// 文脈のフレームバッファーと、結んでいる名前。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Framebuffers {
    /// 名前ごとのもの。`None` は glGenFramebuffers の後、まだ結んでいない名前。
    #[save(1)]
    names: BTreeMap<u32, Option<Framebuffer>>,
    /// 結んでいるフレームバッファー (0 はウィンドウ)。
    #[save(2)]
    bound: u32,
    /// 結んでいるレンダーバッファー。
    #[save(3)]
    pub renderbuffer: u32,
}

/// GL_FRAMEBUFFER だけを受け付ける。
///
/// # 契約
/// - 拒む: 他の相手は [`GlError::InvalidEnum`] @test(sake-gl framebuffer::tests::only_one_target_is_known)
pub const fn target(word: u32) -> Result<(), GlError> {
    if word == FRAMEBUFFER { Ok(()) } else { Err(GlError::InvalidEnum) }
}

/// 名前を `count` 個配る。
///
/// # 契約
/// - 拒む: 負の数は [`GlError::InvalidValue`]、多すぎる数は [`GlError::OutOfMemory`]
/// - 後: 使っていない、続いた 0 でない名前 @test(sake-gl framebuffer::tests::made_names_are_new)
pub(crate) fn hand_out<T>(names: &mut BTreeMap<u32, Option<T>>, count: i32) -> Result<Vec<u32>, GlError> {
    let count = u32::try_from(count).map_err(|_| GlError::InvalidValue)?;
    if count > 0x1_0000 {
        return Err(GlError::OutOfMemory);
    }
    let first = run(names.keys().copied(), count);
    let made: Vec<u32> = (first..first.saturating_add(count)).collect();
    for &name in &made {
        names.insert(name, None);
    }
    Ok(made)
}

impl Framebuffers {
    /// 使っていない名前を作る (glGenFramebuffers)。
    ///
    /// # 契約
    /// - 後: [`hand_out`] の通り @test(sake-gl framebuffer::tests::made_names_are_new)
    pub fn make(&mut self, count: i32) -> Result<Vec<u32>, GlError> {
        hand_out(&mut self.names, count)
    }

    /// 結ぶ (glBindFramebuffer)。
    ///
    /// # 契約
    /// - 拒む: 知らない相手は [`GlError::InvalidEnum`]
    /// - 後: 配っていない名前もそのまま作る (互換パックの実機の通り) @test(sake-gl framebuffer::tests::bound_names_exist)
    pub fn bind(&mut self, Binding { target: word, name }: Binding) -> Result<(), GlError> {
        target(word)?;
        if name != 0 {
            self.names.entry(name).or_default().get_or_insert(Framebuffer::START);
        }
        self.bound = name;
        Ok(())
    }

    /// 消す (glDeleteFramebuffers)。
    ///
    /// # 契約
    /// - 後: 名前が無くなる。結んでいたものを消せばウィンドウに戻る @test(sake-gl framebuffer::tests::bound_names_exist)
    pub fn delete(&mut self, names: &[u32]) {
        for name in names {
            self.names.remove(name);
            if self.bound == *name {
                self.bound = 0;
            }
        }
    }

    /// 名前がフレームバッファーか (glIsFramebuffer)。
    ///
    /// # 契約
    /// - 後: 一度でも結んだ名前なら真 @test(sake-gl framebuffer::tests::bound_names_exist)
    #[must_use]
    pub fn holds(&self, name: u32) -> bool {
        matches!(self.names.get(&name), Some(Some(_)))
    }

    /// 結んでいる名前 (GL_FRAMEBUFFER_BINDING)。
    ///
    /// # 契約
    /// - 後: 0 はウィンドウ @test(sake-gl framebuffer::tests::bound_names_exist)
    #[must_use]
    pub const fn bound(&self) -> u32 {
        self.bound
    }

    /// 結んでいるフレームバッファー。
    ///
    /// # 契約
    /// - 後: ウィンドウなら `None` @test(sake-gl framebuffer::tests::bound_names_exist)
    #[must_use]
    pub fn current(&self) -> Option<&Framebuffer> {
        self.names.get(&self.bound)?.as_ref()
    }

    /// 結んでいるフレームバッファー。
    ///
    /// # 契約
    /// - 後: ウィンドウなら `None` @test(sake-gl framebuffer::tests::bound_names_exist)
    pub fn current_mut(&mut self) -> Option<&mut Framebuffer> {
        self.names.get_mut(&self.bound)?.as_mut()
    }
}
