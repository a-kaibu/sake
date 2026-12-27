//! 読めた組の HLSL は、Direct3D の翻訳器がそのまま命令にできる。

use proptest::prelude::*;
use sake_hlsl::{Entry, Order, compile};
use sake_raster::shading::program;
use sake_shader::preprocess::{Naming, State, Verdict, sealed};

use crate::{Kind, Linked, Refused, Stage, link, read};

/// 入れ物の、命令の区画の語。
fn instructions(code: &[u8]) -> Option<Vec<u32>> {
    let word = |at: usize| code.get(at..at.checked_add(4)?).and_then(|four| four.try_into().ok()).map(u32::from_le_bytes);
    let count = usize::try_from(word(28)?).ok()?;
    let chunk = (0..count).filter_map(|at| usize::try_from(word(at.checked_mul(4)?.checked_add(32)?)?).ok()).find(|&at| {
        matches!(code.get(at..at.saturating_add(4)), Some(b"SHDR" | b"SHEX"))
    })?;
    let size = usize::try_from(word(chunk.checked_add(4)?)?).ok()?;
    (0..size / 4).map(|at| word(chunk.checked_add(8)?.checked_add(at.checked_mul(4)?)?)).collect()
}

/// HLSL を命令にする。できなければ誤りの文。
fn built(source: &str, target: &[u8], stage: program::Stage) -> Result<(), String> {
    let state = State::new(sealed(source.as_bytes()), b"glsl", Vec::new(), false);
    let order = Order { target, entry: Entry::Named(b"main"), flags: 0, effect: 0, torn: None, naming: Naming::Whole, defines: &[] };
    let outcome = compile(state, order).map_err(|halted| format!("{halted:?}"))?;
    let Verdict::Made { code: Some(code), .. } = outcome.verdict else {
        return Err(String::from_utf8_lossy(&outcome.errors).into_owned());
    };
    let words = instructions(&code).ok_or("命令の区画が無い")?;
    program::reader::parse(stage, &words).map(drop).ok_or_else(|| "読めない命令".to_owned())
}

fn pair(vertex: &str, fragment: &str) -> Result<Linked, Refused> {
    link(&read(Stage::Vertex, vertex.as_bytes())?, &read(Stage::Fragment, fragment.as_bytes())?)
}

fn builds(linked: &Linked) {
    assert_eq!(built(&linked.vertex, b"vs_4_0", program::Stage::Vertex), Ok(()), "{}", linked.vertex);
    assert_eq!(built(&linked.pixel, b"ps_4_0", program::Stage::Pixel), Ok(()), "{}", linked.pixel);
}

#[test]
fn the_shortest_pair_becomes_instructions() {
    let linked = pair("void main() { gl_Position = ftransform(); }", "void main() { gl_FragColor = vec4(1.0, 0.0, 0.0, 1.0); }").unwrap();
    assert_eq!(linked.uniforms, [(b"gl_ModelViewProjectionMatrix".to_vec(), Kind::Mat4)]);
    assert_eq!(linked.attributes, [b"gl_Vertex".to_vec()]);
    builds(&linked);
}

#[test]
fn uniforms_attributes_and_varyings_cross_the_stages() {
    let vertex = "#version 120\nuniform mat4 turn; uniform float scale; attribute vec3 tint; varying vec3 shade;\n\
        void main(void) { vec4 p = turn * gl_Vertex; gl_Position = p * scale; shade = tint.bgr * gl_Color.a; }";
    let fragment = "#version 120\nvarying vec3 shade; uniform float scale;\n// 色\nvoid main() { gl_FragColor = vec4(shade, scale); gl_FragColor.xy = -shade.st / 2.0; }";
    let linked = pair(vertex, fragment).unwrap();
    assert_eq!(linked.attributes, [b"gl_Vertex".to_vec(), b"gl_Color".to_vec(), b"tint".to_vec()]);
    assert_eq!(linked.uniforms.len(), 2);
    builds(&linked);
}

#[test]
fn what_is_outside_the_reader_is_refused() {
    let fragment = |text: &str| read(Stage::Fragment, text.as_bytes()).err();
    assert_eq!(fragment("#define A 1\nvoid main() {}"), Some(Refused::Directive));
    assert_eq!(fragment("#version 130\nvoid main() {}"), Some(Refused::Version));
    assert_eq!(fragment("void main( {}"), Some(Refused::Syntax));
    assert_eq!(fragment("void main() {} junk"), Some(Refused::Syntax));
    assert_eq!(fragment("void main() { gl_FragColor = vec4(1.0) }"), Some(Refused::Syntax));
    assert_eq!(fragment("void main() { missing = 1.0; }"), Some(Refused::Name));
    assert_eq!(fragment("void main() { float class = 1.0; }"), Some(Refused::Name));
    assert_eq!(fragment("void main() { float a = 1; }"), Some(Refused::Type));
    assert_eq!(fragment("varying float v; void main() { v = 1.0; }"), Some(Refused::Type));
    assert_eq!(fragment("void main() { vec2 a = vec4(1.0).xg; }"), Some(Refused::Type));
    assert_eq!(fragment("void main() { vec3 a = vec4(1.0) + vec3(1.0); }"), Some(Refused::Type));
    assert_eq!(pair("void main() {}", "varying float v; void main() {}").err(), Some(Refused::Mismatch));
}

/// `vec4` になる式。
fn value() -> impl Strategy<Value = String> {
    let leaf = prop_oneof![Just("u".to_owned()), Just("vec4(1.5)".to_owned()), Just("vec4(u.xy, 1, 2.0)".to_owned()), Just("u.wzyx".to_owned())];
    leaf.prop_recursive(3, 12, 2, |inner| {
        prop_oneof![
            (inner.clone(), prop_oneof![Just("+"), Just("-"), Just("*"), Just("/")], inner.clone()).prop_map(|(a, op, b)| format!("({a}) {op} ({b})")),
            inner.clone().prop_map(|a| format!("-({a})")),
            inner.clone().prop_map(|a| format!("m * ({a})")),
            inner.prop_map(|a| format!("({a}) * 0.5")),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn every_read_pair_is_built_by_the_direct3d_translator(value in value()) {
        let fragment = format!("uniform vec4 u; uniform mat4 m; void main() {{ gl_FragColor = {value}; }}");
        let linked = pair("void main() { gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex; }", &fragment);
        let linked = linked.map_err(|refused| TestCaseError::fail(format!("{refused:?}: {fragment}")))?;
        prop_assert_eq!(built(&linked.pixel, b"ps_4_0", program::Stage::Pixel), Ok(()));
    }
}
