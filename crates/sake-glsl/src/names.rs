//! 言語にあるが読まない名前。これより他の、知らない型や関数の名前はコンパイルに失敗する。

use crate::Refused;
use crate::parse::Parser;
use crate::tokens::{Token, Version};
use crate::tree::Stage;

/// どちらの段にも書ける、1.10 の型と関数。
const UNREAD: [&[u8]; 40] = [
    b"ivec2", b"ivec3", b"ivec4", b"bvec2", b"bvec3", b"bvec4", b"sin", b"cos", b"tan", b"lessThan", b"lessThanEqual", b"greaterThan",
    b"greaterThanEqual", b"equal", b"notEqual", b"any", b"all", b"not", b"texture1D", b"texture1DProj", b"texture2D", b"texture2DProj",
    b"texture3D", b"texture3DProj", b"textureCube", b"shadow1D", b"shadow2D", b"shadow1DProj", b"shadow2DProj", b"noise1", b"noise2",
    b"noise3", b"noise4", b"struct", b"sampler1D", b"sampler2D", b"sampler3D", b"samplerCube", b"sampler1DShadow", b"sampler2DShadow",
];

/// 画素の段だけの関数。
const FRAGMENT: [&[u8]; 3] = [b"dFdx", b"dFdy", b"fwidth"];

/// 頂点の段だけの関数。
const VERTEX: [&[u8]; 10] = [
    b"texture1DLod", b"texture1DProjLod", b"texture2DLod", b"texture2DProjLod", b"texture3DLod", b"texture3DProjLod", b"textureCubeLod",
    b"shadow1DLod", b"shadow2DLod", b"shadow2DProjLod",
];

/// 1.20 からの型と関数。
const LATER: [&[u8]; 11] = [b"mat2x2", b"mat2x3", b"mat2x4", b"mat3x2", b"mat3x3", b"mat3x4", b"mat4x2", b"mat4x3", b"mat4x4", b"outerProduct", b"transpose"];

impl Parser {
    /// 読む型でも組み込み関数でもない名前 `word` が、この版と段の言語にあるか。
    pub(crate) fn exists_unread(&self, word: &[u8]) -> bool {
        let stage = if self.shader.stage == Stage::Vertex { VERTEX.contains(&word) || word == b"shadow1DProjLod" } else { FRAGMENT.contains(&word) };
        stage || UNREAD.contains(&word) || (self.version == Version::V120 && LATER.contains(&word))
    }

    /// 型の所の名前 `word` の断り。名前を宣言する形なら、無い型はコンパイルに失敗する。
    pub(crate) fn no_type(&self, word: &[u8]) -> Refused {
        let declares = matches!(self.peek(), Some(Token::Word(_)));
        if declares && !self.exists_unread(word) { Refused::Invalid } else { Refused::Syntax }
    }
}
