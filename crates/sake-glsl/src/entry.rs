//! 頂点の段の入力。行列の属性は列ごとに入力を一つ使う (guest/gl2matattr.golden)。

use crate::declared::globals;
use crate::fixed;
use crate::kind::Kind;
use crate::spelling::spelled;
use crate::tree::{Shader, Storage};

/// 頂点の段の入力の宣言。
pub(crate) struct Entry {
    /// 入力の構造体と、段の中で読む `i` の宣言。
    pub declared: String,
    /// 入力の `ATTRIB` の番号の順の名前。行列は列の数だけ同じ名前が並ぶ。
    pub attributes: Vec<Vec<u8>>,
    /// `main` の初めに入力を `i` へ移す文。
    pub taken: String,
}

/// 段の中で読む名前 `text` と型を持つ入力の一つ。
struct Read {
    name: Vec<u8>,
    text: String,
    kind: Kind,
}

/// 固定の位置と、読む固定の入力と属性。固定の位置と色は `gl_Vertex` と `gl_Color`。
fn read(vertex: &Shader) -> Vec<Read> {
    let fixed = |name: &str, kind| Read { name: name.as_bytes().to_vec(), text: name.to_owned(), kind };
    let mut made = vec![fixed("gl_Vertex", Kind::Vec4)];
    made.extend(vertex.colored.then(|| fixed("gl_Color", Kind::Vec4)));
    made.extend(vertex.normal.then(|| fixed("gl_Normal", Kind::Vec3)));
    for (unit, used) in fixed::UNITS.iter().zip(vertex.multi) {
        if used {
            made.push(fixed(unit, Kind::Vec4));
        }
    }
    for variable in globals(vertex, Storage::Attribute) {
        if vertex.reads.contains(&variable.name) {
            made.push(Read { name: variable.name.clone(), text: spelled("a_", &variable.name), kind: variable.kind });
        }
    }
    made
}

/// 頂点の段の入力。
pub(crate) fn entry(vertex: &Shader) -> Entry {
    let mut attributes = Vec::new();
    let mut inputs = String::from("struct Input {\n");
    let mut held = String::from("struct Held {\n");
    let mut taken = String::new();
    for Read { name, text, kind } in read(vertex) {
        held.push_str(&format!("    {} {text};\n", kind.hlsl()));
        let Some((columns, rows)) = kind.shape() else {
            inputs.push_str(&format!("    {} {text} : ATTRIB{};\n", kind.hlsl(), attributes.len()));
            taken.push_str(&format!("    i.{text} = input.{text};\n"));
            attributes.push(name);
            continue;
        };
        let mut parts = Vec::new();
        for column in 0..columns {
            let part = spelled(&format!("c{column}_"), &name);
            inputs.push_str(&format!("    float{rows} {part} : ATTRIB{};\n", attributes.len()));
            parts.push(format!("input.{part}"));
            attributes.push(name.clone());
        }
        // HLSL の組み立ては行の順なので、列を行に並べた行列を作って転置する。
        taken.push_str(&format!("    i.{text} = transpose(float{columns}x{rows}({}));\n", parts.join(", ")));
    }
    Entry { declared: format!("{inputs}}};\n{held}}};\nstatic Held i;\n"), attributes, taken }
}
