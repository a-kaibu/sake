//! 組の一様変数と大域の変数の宣言。

use crate::Refused;
use crate::emit::Uniform;
use crate::expression::spelled;
use crate::kind::Kind;
use crate::tree::{Global, Shader, Storage, Variable};

/// 種類が `storage` の大域の変数。
pub(crate) fn globals(shader: &Shader, storage: Storage) -> Vec<&Variable> {
    let mut found = Vec::new();
    for Global { storage: kept, variable, .. } in &shader.globals {
        if *kept == storage {
            found.push(variable);
        }
    }
    found
}

/// 両方の段の一様変数。同じ名前は同じ型と長さ。
pub(crate) fn uniforms(vertex: &Shader, fragment: &Shader) -> Result<Vec<Uniform>, Refused> {
    let mut all: Vec<Uniform> = Vec::new();
    // テクスチャの行列は固定の行列より前に並ぶ (guest/gl2texmatrix)。
    if vertex.textured || fragment.textured {
        let (name, length) = crate::TEXTURE_MATRIX;
        all.push(Uniform { name: name.as_bytes().to_vec(), kind: Kind::Mat4, length: Some(length) });
    }
    for ((&(name, kind), first), second) in crate::MATRICES.iter().zip(vertex.matrices).zip(fragment.matrices) {
        if first || second {
            all.push(Uniform { name: name.as_bytes().to_vec(), kind, length: None });
        }
    }
    for variable in globals(vertex, Storage::Uniform).into_iter().chain(globals(fragment, Storage::Uniform)) {
        let made = Uniform { name: variable.name.clone(), kind: variable.kind, length: variable.length };
        match all.iter().find(|held| held.name == made.name) {
            Some(held) if *held == made => {}
            Some(_) => return Err(Refused::Mismatch),
            None => all.push(made),
        }
    }
    Ok(all)
}

/// 定数の区画。配列の要素は、レジスタの境から始まる。
pub(crate) fn constants(uniforms: &[Uniform]) -> String {
    let mut out = String::new();
    let mut register = 0_usize;
    let mut samplers = String::new();
    let mut units = 0_usize;
    for uniform in uniforms {
        let name = &uniform.name;
        if uniform.kind == Kind::Sampler2D {
            let text = String::from_utf8_lossy(name);
            samplers.push_str(&format!("Texture2D u_{text} : register(t{units});\nSamplerState s_{text} : register(s{units});\n"));
            units = units.saturating_add(1);
            register = register.saturating_add(uniform.registers());
            continue;
        }
        let spelled = if name.starts_with(b"gl_") { String::from_utf8_lossy(name).into_owned() } else { spelled("u_", name) };
        let sized = match uniform.length {
            Some(length) => format!("[{length}]"),
            None => String::new(),
        };
        out.push_str(&format!("    {} {spelled}{sized} : packoffset(c{register});\n", uniform.kind.hlsl()));
        register = register.saturating_add(uniform.registers());
    }
    let block = if out.is_empty() { out } else { format!("cbuffer Uniforms {{\n{out}}};\n") };
    samplers + &block
}
