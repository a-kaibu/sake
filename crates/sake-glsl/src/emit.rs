//! 頂点と画素の組を、Direct3D の翻訳器に渡す HLSL にする。

use sake_save::Save;

use crate::Refused;
use crate::active::{Active, active};
use crate::expression::spelled;
use crate::fixed;
use crate::functions::mangled;
use crate::prelude;
use crate::kind::Kind;
use crate::lower::GIVEN;
use crate::tree::{Function, Global, Parameter, Passing, Shader, Stage, Statement, Storage, Variable};
use crate::write::{body, zeroed};

/// 一様変数の宣言。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Uniform {
    /// 名前。
    pub name: Vec<u8>,
    /// 型。配列なら要素の型。
    pub kind: Kind,
    /// 配列なら要素の数。
    pub length: Option<u16>,
}

impl Uniform {
    /// 場所の数。配列は要素ごとに一つ。
    ///
    /// # 契約
    /// - 後: 配列でなければ 1 @test(uniform_arrays_take_a_place_for_each_element)
    #[must_use]
    pub fn places(&self) -> usize {
        match self.length {
            Some(length) => usize::from(length),
            None => 1,
        }
    }

    /// 使う定数のレジスタの数。
    ///
    /// # 契約
    /// - 後: 場所の数と型のレジスタの数の積 @test(uniform_arrays_take_a_place_for_each_element)
    #[must_use]
    pub fn registers(&self) -> usize {
        self.places().saturating_mul(usize::from(self.kind.registers()))
    }
}

/// 組の翻訳の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linked {
    /// 頂点の段の HLSL (入口は `main`、対象は `vs_4_0`)。
    pub vertex: String,
    /// 画素の段の HLSL (入口は `main`、対象は `ps_4_0`)。
    pub pixel: String,
    /// 一様変数。順に定数のレジスタに置き、`mat4` は 4 個、他は 1 個を使う。固定の行列は [`crate::MATRICES`]。
    pub uniforms: Vec<Uniform>,
    /// 頂点の入力。`ATTRIB` の番号の順。固定の位置と色は `gl_Vertex` と `gl_Color`。
    pub attributes: Vec<Vec<u8>>,
    /// 頂点の段が固定の位置 `gl_Vertex` を読むか。
    pub positioned: bool,
    /// 段の間に色 `gl_FrontColor` を渡すか。
    pub fronted: bool,
    /// 表と裏の色を別に書くプログラムの、画素の段の裏の色の入力のレジスタ。
    pub backed: Option<usize>,
    /// `gl_FragCoord` を入れる画素の段の入力のレジスタ。読まなければ無い。
    pub located: Option<usize>,
    /// `gl_FrontFacing` を入れる画素の段の入力のレジスタ。読まなければ無い。
    pub sided: Option<usize>,
    /// 画素の段が画面の差 (`dFdx` など) を読むなら、`gl_Turned` のレジスタ。
    pub turned: Option<usize>,
    /// 有効な一様変数と属性。決めきれない式があれば無い。
    pub active: Option<Active>,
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
    let mut params = params;
    if let Some(kind) = function.result {
        params.push(format!("inout {} {GIVEN}", kind.hlsl()));
    }
    out.push_str(&format!("void {}({}) {{\n", mangled(at, &function.name), params.join(", ")));
    body(out, statements);
    out.push_str("}\n");
    Ok(())
}

/// 利用者の関数と、`main` の中身の関数。
fn code(shader: &Shader) -> Result<String, Refused> {
    let mut out = String::new();
    for Global { storage, variable, value } in &shader.globals {
        if matches!(storage, Storage::Private | Storage::Constant) {
            out.push_str("static ");
            let name = spelled("g_", &variable.name);
            match variable.length {
                Some(length) => out.push_str(&format!("{} {name}[{length}];\n", variable.kind.hlsl())),
                None => body(&mut out, &[Statement::Declare(name, variable.kind, value.clone())]),
            }
        }
    }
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
    for Global { storage, variable, .. } in &shader.globals {
        if let (Storage::Private, Some(length)) = (storage, variable.length) {
            zeroed(&mut out, &spelled("g_", &variable.name), variable.kind, length);
        }
    }
    body(&mut out, &shader.body);
    out.push_str("}\n");
    Ok(out)
}

/// 種類が `storage` の大域の変数。
fn globals(shader: &Shader, storage: Storage) -> Vec<&Variable> {
    let mut found = Vec::new();
    for Global { storage: kept, variable, .. } in &shader.globals {
        if *kept == storage {
            found.push(variable);
        }
    }
    found
}

/// 両方の段の一様変数。同じ名前は同じ型と長さ。
fn uniforms(vertex: &Shader, fragment: &Shader) -> Result<Vec<Uniform>, Refused> {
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
fn constants(uniforms: &[Uniform]) -> String {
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
    // 段の間の色は一番初めに置く。平らな陰の描き方が、この位置の値を置き換える。
    let fronted = vertex.fronted || fragment.fronted || vertex.backed;
    if fronted {
        between.push_str("    float4 gl_FrontColor : VARY0;\n");
        at = 1;
    }
    // 画素を作る側が画素ごとに入れる値。頂点の段は書かない。
    let mut drawn = [None; 3];
    for (made, (used, name)) in drawn.iter_mut().zip([(fragment.located, "float2 gl_FragCoord"), (fragment.sided, "float4 gl_FrontFacing"), (fragment.sloped, "float4 gl_Turned")]) {
        if used {
            between.push_str(&format!("    {name} : VARY{at};\n"));
            // 位置の次が段の間の値の初めのレジスタ。
            *made = Some(at.saturating_add(1));
            at = at.saturating_add(1);
        }
    }
    let [located, sided, turned] = drawn;
    let coords = vertex.coords.max(fragment.coords);
    if coords != 0 {
        between.push_str(&format!("    float4 gl_TexCoord[{coords}] : VARY{at};\n"));
        at = at.saturating_add(usize::from(coords));
    }
    for variable in &passed {
        let (sized, elements) = match variable.length {
            Some(length) => (format!("[{length}]"), usize::from(length)),
            None => (String::new(), 1),
        };
        between.push_str(&format!("    {} {}{sized} : VARY{at};\n", variable.kind.hlsl(), spelled("v_", &variable.name)));
        at = at.saturating_add(usize::from(variable.kind.registers()).saturating_mul(elements));
    }
    // 裏の色。表の色を書かないプログラムでは、裏の色が両面の色になる (guest/gl2backcolor.golden)。
    let mut backed = None;
    if vertex.backed {
        between.push_str(&format!("    float4 gl_BackColor : VARY{at};\n"));
        backed = vertex.fronted.then_some(at.saturating_add(1));
    }
    between.push_str("};\n");

    let mut attributes = vec![b"gl_Vertex".to_vec()];
    let mut inputs = String::from("struct Input {\n    float4 gl_Vertex : ATTRIB0;\n");
    let colored = vertex.colored.then(|| (b"gl_Color".to_vec(), "gl_Color".to_owned(), Kind::Vec4));
    let normal = vertex.normal.then(|| (b"gl_Normal".to_vec(), "gl_Normal".to_owned(), Kind::Vec3));
    let mut own = Vec::new();
    for variable in globals(vertex, Storage::Attribute) {
        if vertex.reads.contains(&variable.name) {
            own.push((variable.name.clone(), spelled("a_", &variable.name), variable.kind));
        }
    }
    let mut multi = Vec::new();
    for (unit, used) in fixed::UNITS.iter().zip(vertex.multi) {
        if used {
            multi.push((unit.as_bytes().to_vec(), (*unit).to_owned(), Kind::Vec4));
        }
    }
    for (name, text, kind) in colored.into_iter().chain(normal).chain(multi).chain(own) {
        inputs.push_str(&format!("    {} {text} : ATTRIB{};\n", kind.hlsl(), attributes.len()));
        attributes.push(name);
    }
    inputs.push_str("};\n");

    // 頂点の色は、補間の前に 0 から 1 に止める。
    let clamped = match (fronted, vertex.backed, vertex.fronted) {
        (_, true, true) => "    o.gl_FrontColor = saturate(o.gl_FrontColor);\n    o.gl_BackColor = saturate(o.gl_BackColor);\n",
        (_, true, false) => "    o.gl_FrontColor = saturate(o.gl_BackColor);\n",
        (true, false, _) => "    o.gl_FrontColor = saturate(o.gl_FrontColor);\n",
        (false, false, _) => "",
    };
    let prelude = prelude::definitions();
    let first = format!(
        "{prelude}{constants}{inputs}{between}static Input i;\nstatic Between o;\n{}Between main(Input input) {{\n    i = input;\n    o = (Between)0;\n    glsl_main();\n{clamped}    return o;\n}}\n",
        code(vertex)?
    );
    let (declared, cleared, returned) = if fragment.outputs == [false, true] {
        ("static float4 o_data[8];\n", "    o_data = (float4[8])0;\n", "o_data[0]")
    } else {
        ("static float4 o_color;\n", "    o_color = (float4)0;\n", "o_color")
    };
    let second = format!(
        "{prelude}{constants}{between}static Between i;\n{declared}{}float4 main(Between input) : SV_Target {{\n    i = input;\n{cleared}    glsl_main();\n    return {returned};\n}}\n",
        code(fragment)?
    );
    let active = active(vertex, fragment, &uniforms);
    Ok(Linked { vertex: first, pixel: second, uniforms, attributes, positioned: vertex.positioned, fronted, backed, located, sided, turned, active })
}
