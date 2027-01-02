//! 片方の段だけの組。欠けた段は固定の機能が受け持つので、一様変数と属性の一覧はある段だけから決まる。一覧を作るために、何も足さない
//! 段を相手にする。この組の命令は描くのに使わない。

use crate::Refused;
use crate::emit::{Linked, link};
use crate::parse::read;
use crate::tree::{Shader, Stage, Storage};

/// 一様変数を持たず、段の間の値を読まない画素の段。
const PIXEL: &[u8] = b"void main() { gl_FragColor = vec4(1.0); }";
/// 一様変数も属性も読まない頂点の段。
const VERTEX: &[u8] = b"void main() { gl_Position = vec4(0.0); }";

/// 段 `shader` だけの組。
///
/// # Errors
///
/// [`link`] の受けない段は [`Refused`]。
pub fn link_alone(shader: &Shader) -> Result<Linked, Refused> {
    match shader.stage {
        Stage::Vertex => link(shader, &read(Stage::Fragment, PIXEL)?),
        Stage::Fragment => {
            let mut vertex = read(Stage::Vertex, VERTEX)?;
            // 画素の段の読む `varying` は、相手が宣言していないと組にできない。
            for global in &shader.globals {
                if global.storage == Storage::Varying {
                    vertex.globals.push(global.clone());
                }
            }
            link(&vertex, shader)
        }
    }
}
