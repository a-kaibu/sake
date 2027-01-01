//! 有効な一様変数と属性の一覧 (glGetActiveUniform と glGetActiveAttrib)。配列は `name[0]` で、大きさは読む一番後ろの要素まで。
//! 測ったことは guest/gl2active.golden。

use sake_glsl::{Active, Kind, Listed};

use super::Shaders;
use crate::error::GlError;

/// 一覧の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Which {
    /// 一様変数。
    Uniforms,
    /// 頂点の属性。
    Attributes,
}

/// 一覧の一つの、答える形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    /// 名前。
    pub(crate) name: Vec<u8>,
    /// 要素の数。
    pub(crate) size: u32,
    /// 型の語。
    pub(crate) word: u32,
}

/// 型の語。
const fn word(kind: Kind) -> u32 {
    match kind {
        Kind::Int => 0x1404,
        Kind::Bool => 0x8b56,
        Kind::Float => 0x1406,
        Kind::Vec2 => 0x8b50,
        Kind::Vec3 => 0x8b51,
        Kind::Vec4 => 0x8b52,
        Kind::Ivec2 => 0x8b53,
        Kind::Ivec3 => 0x8b54,
        Kind::Ivec4 => 0x8b55,
        Kind::Bvec2 => 0x8b57,
        Kind::Bvec3 => 0x8b58,
        Kind::Bvec4 => 0x8b59,
        Kind::Mat2 => 0x8b5a,
        Kind::Mat3 => 0x8b5b,
        Kind::Mat4 => 0x8b5c,
        Kind::Mat2x3 => 0x8b65,
        Kind::Mat2x4 => 0x8b66,
        Kind::Mat3x2 => 0x8b67,
        Kind::Mat3x4 => 0x8b68,
        Kind::Mat4x2 => 0x8b69,
        Kind::Mat4x3 => 0x8b6a,
        Kind::Sampler2D => 0x8b5e,
        Kind::Sampler1D => 0x8b5d,
    }
}

/// 一覧の一つの答える形。
fn entry(listed: &Listed) -> Entry {
    let mut name = listed.name.clone();
    if listed.size.is_some() {
        name.extend_from_slice(b"[0]");
    }
    let size = match listed.size {
        Some(size) => u32::from(size),
        None => 1,
    };
    Entry { name, size, word: word(listed.kind) }
}

impl Shaders {
    /// プログラム `program` の、リンクできたが有効な一覧を決めきれないか。
    pub(crate) fn unsettled(&mut self, program: u32) -> Result<bool, GlError> {
        let linked = self.program(program)?.linked.as_ref();
        Ok(linked.and_then(|linked| linked.built.as_deref()).is_some_and(|built| built.active.is_none()))
    }

    /// 有効な一覧。リンクしていなければ空で、決めきれなければ `None`。
    pub(crate) fn listed(&mut self, program: u32, which: Which) -> Result<Option<Vec<Entry>>, GlError> {
        let Some(linked) = self.program(program)?.linked.as_ref() else { return Ok(Some(Vec::new())) };
        let Some(Active { uniforms, attributes }) = linked.built.as_deref().and_then(|built| built.active.as_ref()) else { return Ok(None) };
        let listed = match which {
            Which::Uniforms => uniforms,
            Which::Attributes => attributes,
        };
        Ok(Some(listed.iter().map(entry).collect()))
    }
}
