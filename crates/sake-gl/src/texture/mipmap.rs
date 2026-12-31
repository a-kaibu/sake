//! glGenerateMipmap: 今のテクスチャの段 0 から、辺が 1 になるまでの段を作る。

use sake_winapi::args::GlEnum;
use sake_winapi::step::Halt;

use super::Target;
use super::level::Unmeasured;
use crate::cases::GlCase;
use crate::context::Context;
use crate::error::GlError;
use crate::shared::Shared;

#[cfg(test)]
mod tests;

/// GL_TEXTURE_1D。
const TEXTURE_1D: u32 = 0x0de0;
/// GL_TEXTURE_2D。
const TEXTURE_2D: u32 = 0x0de1;

impl Context {
    /// 種類 `target` の今のテクスチャの段を作る。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間と画像の無いテクスチャは [`GlError::InvalidOperation`]、知らない種類は [`GlError::InvalidEnum`]、
    ///   縮め方を測っていない画像は [`GlCase::UnmeasuredMipmap`]
    /// - 後: 段 0 から半分ずつの段が置かれる @test(sake-gl texture::mipmap::tests::levels_are_made_down_to_one_texel)
    pub(crate) fn generate_mipmap(&mut self, shared: &mut Shared, GlEnum(word): GlEnum) -> Result<(), Halt> {
        let target = self.outside().and(match word {
            TEXTURE_1D => Ok(Target::Line),
            TEXTURE_2D => Ok(Target::Plane),
            _ => Err(GlError::InvalidEnum),
        });
        let Some(target) = self.noted(target) else { return Ok(()) };
        let object = self.textures.object_mut(shared, target);
        let Some(first) = object.level(0).filter(|level| level.looks().width != 0 && level.looks().height != 0) else {
            self.record(GlError::InvalidOperation);
            return Ok(());
        };
        let mut made = first.halved();
        let mut at = 0_usize;
        loop {
            let level = match made {
                Ok(Some(level)) => level,
                Ok(None) => return Ok(()),
                Err(Unmeasured) => return Err(Halt::Refused(GlCase::UnmeasuredMipmap.into())),
            };
            made = level.halved();
            at = at.saturating_add(1);
            object.load(at, level);
        }
    }
}
