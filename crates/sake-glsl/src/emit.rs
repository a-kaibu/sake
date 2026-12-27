//! 頂点と画素の組を、Direct3D の翻訳器に渡す HLSL にする。

use crate::Refused;
use crate::expression::spelled;
use crate::functions::mangled;
use crate::prelude;
use crate::kind::{Kind, Sides};
use crate::tree::{Expr, Function, Global, Node, Parameter, Passing, Shader, Stage, Statement, Storage, Variable};

/// 組の翻訳の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linked {
    /// 頂点の段の HLSL (入口は `main`、対象は `vs_4_0`)。
    pub vertex: String,
    /// 画素の段の HLSL (入口は `main`、対象は `ps_4_0`)。
    pub pixel: String,
    /// 一様変数。順に定数のレジスタに置き、`mat4` は 4 個、他は 1 個を使う。固定の行列は `gl_ModelViewProjectionMatrix`。
    pub uniforms: Vec<(Vec<u8>, Kind)>,
    /// 頂点の入力。`ATTRIB` の番号の順。固定の位置と色は `gl_Vertex` と `gl_Color`。
    pub attributes: Vec<Vec<u8>>,
}

/// 括弧に入れた引数の並び。
fn list(out: &mut String, parts: &[Expr]) {
    out.push('(');
    for (at, part) in parts.iter().enumerate() {
        out.push_str(if at == 0 { "" } else { ", " });
        written(out, part);
    }
    out.push(')');
}

/// 式を HLSL で書く。
fn written(out: &mut String, expr: &Expr) {
    match &expr.node {
        Node::Literal(text) => out.push_str(&String::from_utf8_lossy(text)),
        Node::Name(name) => out.push_str(name),
        Node::Build(parts) => {
            // 一つの値は型の付け替え、複数は成分を並べた組み立て。
            if parts.len() == 1 {
                out.push_str(&format!("({})", expr.kind.hlsl()));
            } else {
                out.push_str(expr.kind.hlsl());
            }
            list(out, parts);
        }
        Node::Columns(parts) => {
            // HLSL の組み立ては行の順なので、並べた後で転置して列の順にする。
            out.push_str("transpose(");
            out.push_str(expr.kind.hlsl());
            list(out, parts);
            out.push(')');
        }
        Node::Call(name, parts) => {
            out.push_str(name);
            list(out, parts);
        }
        Node::Componentwise(parts) => {
            out.push('(');
            for (at, part) in parts.iter().enumerate() {
                out.push_str(if at == 0 { "" } else { " * " });
                written(out, part);
            }
            out.push(')');
        }
        Node::Pick(value, letters) => {
            written(out, value);
            out.push('.');
            out.push_str(letters);
        }
        Node::Negate(value) => {
            out.push_str("(-");
            written(out, value);
            out.push(')');
        }
        Node::Binary(operator, left, right) => {
            // 行列との積は線形代数の積。定数は列ごとのレジスタなので、`mul` の順は GLSL と同じ。
            let algebra = operator.linear(Sides { left: left.kind, right: right.kind });
            out.push_str(if algebra { "mul(" } else { "(" });
            written(out, left);
            out.push(' ');
            out.push_str(if algebra { "," } else { operator.mark() });
            out.push(' ');
            written(out, right);
            out.push(')');
        }
    }
}

/// 関数の中の文の並び。
fn body(out: &mut String, statements: &[Statement]) {
    for statement in statements {
        out.push_str("    ");
        let value = match statement {
            Statement::Declare(Variable { name, kind }, value) => {
                out.push_str(kind.hlsl());
                out.push(' ');
                out.push_str(&spelled("l_", name));
                out.push_str(" = ");
                Some(value)
            }
            Statement::Assign(target, value) => {
                out.push_str(target);
                out.push_str(" = ");
                Some(value)
            }
            Statement::Return(value) => {
                out.push_str("return ");
                value.as_ref()
            }
            Statement::Invoke(called, arguments) => {
                out.push_str(called);
                list(out, arguments);
                None
            }
        };
        if let Some(value) = value {
            written(out, value);
        }
        out.push_str(";\n");
    }
}

/// `at` 番の関数を、呼ぶ先の後に書く。`main` から呼ばない関数は書かない。
fn defined(out: &mut String, functions: &[Function], at: usize, done: &mut [bool]) -> Result<(), Refused> {
    match done.get_mut(at) {
        Some(done) if !*done => *done = true,
        _ => return Ok(()),
    }
    let function = functions.get(at).ok_or(Refused::Mismatch)?;
    for &next in &function.calls {
        defined(out, functions, next, done)?;
    }
    // 中身の無い関数の呼び出しは、リンクに失敗する。
    let statements = function.body.as_ref().ok_or(Refused::Mismatch)?;
    let params: Vec<String> = function.params.iter().map(|Parameter { passing, variable }| {
        let passing = match passing {
            Passing::In => "in",
            Passing::Out => "out",
            Passing::Inout => "inout",
        };
        format!("{passing} {} {}", variable.kind.hlsl(), spelled("l_", &variable.name))
    }).collect();
    let gives = match function.result {
        Some(kind) => kind.hlsl(),
        None => "void",
    };
    out.push_str(&format!("{gives} {}({}) {{\n", mangled(at, &function.name), params.join(", ")));
    body(out, statements);
    out.push_str("}\n");
    Ok(())
}

/// 利用者の関数と、`main` の中身の関数。
fn code(shader: &Shader) -> Result<String, Refused> {
    let mut out = String::new();
    let mut done = vec![false; shader.functions.len()];
    for &called in &shader.calls {
        defined(&mut out, &shader.functions, called, &mut done)?;
    }
    // 呼ばない関数の中の呼び出しも、中身が要る。
    for function in &shader.functions {
        if function.calls.iter().any(|&next| shader.functions.get(next).is_some_and(|next| next.body.is_none())) {
            return Err(Refused::Mismatch);
        }
    }
    out.push_str("void glsl_main() {\n");
    body(&mut out, &shader.body);
    out.push_str("}\n");
    Ok(out)
}

/// 種類が `storage` の大域の変数。
fn globals(shader: &Shader, storage: Storage) -> Vec<&Variable> {
    let mut found = Vec::new();
    for Global { storage: kept, variable } in &shader.globals {
        if *kept == storage {
            found.push(variable);
        }
    }
    found
}

/// 両方の段の一様変数。同じ名前は同じ型。
fn uniforms(vertex: &Shader, fragment: &Shader) -> Result<Vec<(Vec<u8>, Kind)>, Refused> {
    let mut all: Vec<(Vec<u8>, Kind)> = Vec::new();
    if vertex.transformed || fragment.transformed {
        all.push((b"gl_ModelViewProjectionMatrix".to_vec(), Kind::Mat4));
    }
    for variable in globals(vertex, Storage::Uniform).into_iter().chain(globals(fragment, Storage::Uniform)) {
        match all.iter().find(|(name, _)| *name == variable.name) {
            Some(&(_, kind)) if kind == variable.kind => {}
            Some(_) => return Err(Refused::Mismatch),
            None => all.push((variable.name.clone(), variable.kind)),
        }
    }
    Ok(all)
}

/// 定数の区画。
fn constants(uniforms: &[(Vec<u8>, Kind)]) -> String {
    let mut out = String::new();
    let mut register = 0_usize;
    for (name, kind) in uniforms {
        let spelled = if name.starts_with(b"gl_") { String::from_utf8_lossy(name).into_owned() } else { spelled("u_", name) };
        out.push_str(&format!("    {} {spelled} : packoffset(c{register});\n", kind.hlsl()));
        register = register.saturating_add(usize::from(kind.registers()));
    }
    if out.is_empty() { out } else { format!("cbuffer Uniforms {{\n{out}}};\n") }
}

/// 頂点と画素の組を一つにする。画素の段の `varying` は、頂点の段が同じ型で宣言する。
///
/// # Errors
///
/// 段が違うか、間の変数の型が合わなければ [`Refused`]。
pub fn link(vertex: &Shader, fragment: &Shader) -> Result<Linked, Refused> {
    if vertex.stage != Stage::Vertex || fragment.stage != Stage::Fragment {
        return Err(Refused::Mismatch);
    }
    let passed = globals(vertex, Storage::Varying);
    if globals(fragment, Storage::Varying).into_iter().any(|wanted| !passed.contains(&wanted)) {
        return Err(Refused::Mismatch);
    }
    let uniforms = uniforms(vertex, fragment)?;
    let constants = constants(&uniforms);
    let mut between = String::from("struct Between {\n    float4 gl_Position : SV_Position;\n");
    let mut at = 0_usize;
    for variable in &passed {
        between.push_str(&format!("    {} {} : VARY{at};\n", variable.kind.hlsl(), spelled("v_", &variable.name)));
        at = at.saturating_add(usize::from(variable.kind.registers()));
    }
    between.push_str("};\n");

    let mut attributes = vec![b"gl_Vertex".to_vec()];
    let mut inputs = String::from("struct Input {\n    float4 gl_Vertex : ATTRIB0;\n");
    let colored = vertex.colored.then(|| (b"gl_Color".to_vec(), "gl_Color".to_owned(), Kind::Vec4));
    let own = globals(vertex, Storage::Attribute).into_iter().map(|variable| (variable.name.clone(), spelled("a_", &variable.name), variable.kind));
    for (name, text, kind) in colored.into_iter().chain(own) {
        inputs.push_str(&format!("    {} {text} : ATTRIB{};\n", kind.hlsl(), attributes.len()));
        attributes.push(name);
    }
    inputs.push_str("};\n");

    let prelude = prelude::definitions();
    let first = format!(
        "{prelude}{constants}{inputs}{between}static Input i;\nstatic Between o;\n{}Between main(Input input) {{\n    i = input;\n    o = (Between)0;\n    glsl_main();\n    return o;\n}}\n",
        code(vertex)?
    );
    let second = format!(
        "{prelude}{constants}{between}static Between i;\nstatic float4 o_color;\n{}float4 main(Between input) : SV_Target {{\n    i = input;\n    o_color = (float4)0;\n    glsl_main();\n    return o_color;\n}}\n",
        code(fragment)?
    );
    Ok(Linked { vertex: first, pixel: second, uniforms, attributes })
}
