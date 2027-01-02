//! GLSL の読み取り。シェーダーの字句を前処理の切り出しで分け、型を調べ、頂点と画素の組を HLSL にする。
//! HLSL は Direct3D と同じ翻訳器が命令にするので、GLSL のための命令の生成は持たない。
//!
//! 読める書き方の外は、コンパイルの成否を推し量らずに [`Refused`] で断る。

/// 固定の行列の名前と型。順に、法線の行列、投影とモデルビューの積、投影、モデルビュー (有効な一様変数の一覧の順、guest/gl2normal)。
pub const MATRICES: [(&str, Kind); 4] = [("gl_NormalMatrix", Kind::Mat3), ("gl_ModelViewProjectionMatrix", Kind::Mat4), ("gl_ProjectionMatrix", Kind::Mat4), ("gl_ModelViewMatrix", Kind::Mat4)];

/// テクスチャの行列の配列の名前と長さ (互換パックの GL_MAX_TEXTURE_COORDS)。有効な一覧の長さは、読む一番後ろの番号まで (guest/gl2texmatrix)。
pub const TEXTURE_MATRIX: (&str, u16) = ("gl_TextureMatrix", 8);

mod active;
mod algebra;
mod alone;
mod build;
mod arrays;
mod builtins;
mod construct;
mod declared;
mod emit;
mod entry;
mod expression;
mod fixed;
mod flow;
mod fragment;
mod functions;
mod globals;
mod names;
mod kind;
mod loops;
mod lower;
mod operators;
mod parse;
mod prelude;
mod records;
mod relational;
mod source;
mod spelling;
mod statement;
mod textures;
mod tokens;
mod tree;
mod write;

#[cfg(test)]
mod tests;

pub use self::active::{Active, Listed};
pub use self::alone::link_alone;
pub use self::build::Built;
pub use self::emit::{Backed, Linked, Uniform, link};
pub use self::kind::Kind;
pub use self::parse::read;
pub use self::tree::{Shader, Stage};

/// 読める書き方の外。実機がコンパイルできるかを sake は答えない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 読まない前処理の指令か、前処理の切り出しが誤りにする字句。
    Directive,
    /// 1.10 と 1.20 の他の版。
    Version,
    /// 読まない文法。
    Syntax,
    /// 知らない名前か、宣言できない名前。
    Name,
    /// 型が合わないか、書けない所への代入。
    Type,
    /// 頂点と画素の間の varying か、一様変数の型が合わない組。
    Mismatch,
    /// 読めた組を、Direct3D の翻訳器が命令にできない。
    Translation,
    /// 値を書く前の変数を読みうる。言語では不定で、実機の値は翻訳器の最適化で決まる (guest/gl2undef)。
    Unassigned,
    /// 言語の決まりで、必ずコンパイルに失敗する (guest/gl2types.golden)。
    Invalid,
}
