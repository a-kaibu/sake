//! リンクした組の、有効な一様変数と属性の一覧。Windows の翻訳器は答えに関わらない読み出しを落とすので、
//! 型の付いた木を値の出どころを持ったまま実行して、出力に届く読み出しだけを数える (guest/gl2active.golden)。

mod eval;
mod invoke;
mod memory;
mod operators;
mod run;
mod value;

use sake_save::Save;

use crate::kind::Kind;
use crate::tree::{Shader, Storage};
use crate::Uniform;
use self::run::{Outputs, outputs};
use self::value::Source;

/// 一覧の一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Listed {
    /// 名前。配列は `[0]` を付けない。
    pub name: Vec<u8>,
    /// 型。配列なら要素の型。
    pub kind: Kind,
    /// 配列なら、読む一番後ろの要素までの数。
    pub size: Option<u16>,
}

/// 有効な一様変数と属性。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Active {
    /// 固定の行列、頂点の段の宣言の順、画素の段の宣言の順。
    pub uniforms: Vec<Listed>,
    /// 単位 1 と 0 の座標、固定の色、法線、固定の位置、宣言の順。
    pub attributes: Vec<Listed>,
}

/// 名前が `name` の一様変数の、読む一番後ろの要素の次の番号。読まなければ `None`。
fn used(read: &Outputs, name: &[u8]) -> Option<u16> {
    read.sources
        .iter()
        .filter_map(|source| match source {
            Source::Uniform(text, element) if text.as_slice() == name => Some(element.saturating_add(1)),
            Source::Uniform(..) | Source::Attribute(_) | Source::Varying(_) => None,
        })
        .max()
}

/// 有効な一覧。答えに関わるかを決めきれない式があれば `None`。
pub(crate) fn active(vertex: &Shader, fragment: &Shader, uniforms: &[Uniform]) -> Option<Active> {
    let pixel = outputs(fragment, uniforms, &[])?;
    let mut passed = Vec::new();
    for source in &pixel.sources {
        if let Source::Varying(name) = source {
            passed.push(name.clone());
        }
    }
    let position = outputs(vertex, uniforms, &passed)?;
    // 属性は、画素の段が読まない varying に渡るだけでも有効。
    let mut every = Vec::new();
    for global in &vertex.globals {
        if global.storage == Storage::Varying {
            every.push(global.variable.name.clone());
        }
    }
    every.extend([b"gl_FrontColor".to_vec(), b"gl_TexCoord".to_vec()]);
    let carried = outputs(vertex, uniforms, &every)?;
    let mut listed = Vec::new();
    for uniform in uniforms {
        let past = used(&pixel, &uniform.name).max(used(&position, &uniform.name));
        if let Some(past) = past {
            listed.push(Listed { name: uniform.name.clone(), kind: uniform.kind, size: uniform.length.map(|_| past) });
        }
    }
    let read = |name: &[u8]| carried.sources.contains(&Source::Attribute(name.to_vec()));
    let mut attributes = Vec::new();
    let [first, second] = crate::fixed::UNITS;
    for name in [second.as_bytes(), first.as_bytes(), b"gl_Color", b"gl_Normal", b"gl_Vertex"] {
        if read(name) {
            let kind = if name == b"gl_Normal" { Kind::Vec3 } else { Kind::Vec4 };
            attributes.push(Listed { name: name.to_vec(), kind, size: None });
        }
    }
    for global in &vertex.globals {
        if global.storage == Storage::Attribute && read(&global.variable.name) {
            attributes.push(Listed { name: global.variable.name.clone(), kind: global.variable.kind, size: None });
        }
    }
    Some(Active { uniforms: listed, attributes })
}

#[cfg(test)]
mod tests {
    use crate::{Stage, link, read};

    /// 頂点の段 `body` と定数の画素の段の、有効な一様変数の名前。
    fn uniforms(body: &str) -> Option<Vec<String>> {
        let vertex = format!("uniform float a;\nuniform float b;\nuniform float u[8];\n{body}");
        let vertex = read(Stage::Vertex, vertex.as_bytes()).unwrap();
        let fragment = read(Stage::Fragment, b"void main() { gl_FragColor = vec4(1.0); }").unwrap();
        let active = link(&vertex, &fragment).unwrap().active?;
        Some(active.uniforms.iter().map(|listed| format!("{}{:?}", String::from_utf8_lossy(&listed.name), listed.size)).collect())
    }

    #[test]
    fn cancelling_expressions_are_not_settled() {
        assert_eq!(uniforms("void main() { gl_Position = gl_Vertex * (a - a); }"), None);
        assert_eq!(uniforms("void main() { gl_Position = gl_Vertex * mix(a, b, 1.0); }"), None);
    }

    #[test]
    fn loops_that_may_leave_keep_the_elements_they_reach() {
        let early = "void main() { float s = 0.0; for (int i = 0; i < 3; i++) { if (s > a) { break; } s += u[i]; } gl_Position = gl_Vertex * s; }";
        assert_eq!(uniforms(early), Some(vec!["aNone".to_owned(), "uSome(3)".to_owned()]));
        // 値で終わりの決まらない繰り返しは、全ての要素まで読みうる。
        let endless = "void main() { float s = 0.0; int i = 0; while (s < a) { s += u[i]; i++; } gl_Position = gl_Vertex * s; }";
        assert_eq!(uniforms(endless), Some(vec!["aNone".to_owned(), "uSome(8)".to_owned()]));
    }

    #[test]
    fn writes_through_functions_reach_the_output() {
        let body = "void set(out float x, float y) { x = y; }\nvoid main() { float kept; float lost; set(kept, a); set(lost, b); gl_Position = gl_Vertex * kept; }";
        assert_eq!(uniforms(body), Some(vec!["aNone".to_owned()]));
    }
}
