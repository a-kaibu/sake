//! 読めた組の HLSL は、Direct3D の翻訳器がそのまま命令にできる。

use proptest::prelude::*;

use crate::{Kind, Linked, Refused, Stage, link, read};

fn pair(vertex: &str, fragment: &str) -> Result<Linked, Refused> {
    link(&read(Stage::Vertex, vertex.as_bytes())?, &read(Stage::Fragment, fragment.as_bytes())?)
}

fn builds(linked: &Linked) {
    assert_eq!(linked.clone().build().map(drop), Ok(()), "{}\n{}", linked.vertex, linked.pixel);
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
    assert_eq!(fragment("void main() { float class = 1.0; }"), Some(Refused::Invalid));
    assert_eq!(fragment("void main() { float a = 1; }"), Some(Refused::Invalid));
    assert_eq!(fragment("varying float v; void main() { v = 1.0; }"), Some(Refused::Invalid));
    assert_eq!(fragment("void main() { vec2 a = vec4(1.0).xg; }"), Some(Refused::Invalid));
    assert_eq!(fragment("void main() { vec3 a = vec4(1.0) + vec3(1.0); }"), Some(Refused::Invalid));
    assert_eq!(pair("void main() {}", "varying float v; void main() {}").err(), Some(Refused::Mismatch));
}

#[test]
fn integers_become_floats_from_version_120() {
    let fragment = |version: &str, text: &str| read(Stage::Fragment, format!("{version}void main() {{ {text} }}").as_bytes()).err();
    for text in ["float a = 1;", "float a = 2.0 * 1;", "gl_FragColor = vec4(1.0) * -1;", "float a = 1.0; a = 1 + 2;"] {
        assert_eq!(fragment("", text), Some(Refused::Invalid), "{text}");
        assert_eq!(fragment("#version 110\n", text), Some(Refused::Invalid), "{text}");
        assert_eq!(fragment("#version 120\n", text), None, "{text}");
    }
    // 整数のベクトルへの変換は、どの版でも無い。
    assert_eq!(fragment("#version 120\n", "vec4 a = 1;"), Some(Refused::Invalid));
    builds(&pair("#version 120\nvoid main() { gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex * 2; }", "#version 120\nvoid main() { float a = 1 + 2; gl_FragColor = vec4(a) / 4; }").unwrap());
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
        prop_assert_eq!(linked.build().map(drop), Ok(()));
    }
}
