//! 読めた組の HLSL は、Direct3D の翻訳器がそのまま命令にできる。

use proptest::prelude::*;

use crate::{Uniform, Kind, Linked, Refused, Stage, link, read};

fn pair(vertex: &str, fragment: &str) -> Result<Linked, Refused> {
    link(&read(Stage::Vertex, vertex.as_bytes())?, &read(Stage::Fragment, fragment.as_bytes())?)
}

fn builds(linked: &Linked) {
    assert_eq!(linked.clone().build().map(drop), Ok(()), "{}\n{}", linked.vertex, linked.pixel);
}

#[test]
fn the_shortest_pair_becomes_instructions() {
    let linked = pair("void main() { gl_Position = ftransform(); }", "void main() { gl_FragColor = vec4(1.0, 0.0, 0.0, 1.0); }").unwrap();
    assert_eq!(linked.uniforms, [Uniform { name: b"gl_ModelViewProjectionMatrix".to_vec(), kind: Kind::Mat4, length: None }]);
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
    for (text, refused) in [
        ("#line 3\nvoid main() {}", Refused::Directive),
        ("#version 130\nvoid main() {}", Refused::Version),
        ("void main( {}", Refused::Syntax),
        ("void main() {} junk", Refused::Syntax),
        ("void main() { gl_FragColor = vec4(1.0) }", Refused::Syntax),
        ("void main() { missing = 1.0; }", Refused::Name),
        ("void main() { float a = saturate(1.0); }", Refused::Invalid),
        ("const float k = 1.0; void main() { k = 2.0; }", Refused::Invalid),
        ("void main() { vec2 a = vec2(1.0, 2.0, 3.0); }", Refused::Invalid),
        ("void main() { float a = missing; }", Refused::Invalid),
        ("void main() { if (1) {} }", Refused::Invalid),
        ("void main() { float a = 1.0 % 2.0; }", Refused::Invalid),
        ("void main() { float class = 1.0; }", Refused::Invalid),
        ("void main() { float a = 1; }", Refused::Invalid),
        ("varying float v; void main() { v = 1.0; }", Refused::Invalid),
        ("void main() { vec2 a = vec4(1.0).xg; }", Refused::Invalid),
        ("void main() { vec3 a = vec4(1.0) + vec3(1.0); }", Refused::Invalid),
    ] {
        assert_eq!(read(Stage::Fragment, text.as_bytes()).err(), Some(refused), "{text}");
    }
    assert_eq!(pair("void main() {}", "varying float v; void main() {}").err(), Some(Refused::Mismatch));
}

/// `gl_FragCoord` は `x` と `y` だけを読む。奥行きと四つ目は下の桁を出せないので断る。
#[test]
fn the_window_position_is_read_only_across_and_down() {
    let drawn = "void main() { gl_Position = ftransform(); }";
    for (kind, picked, answer) in [("float", "x", None), ("vec2", "yx", None), ("float", "z", Some(Refused::Name)), ("float", "w", Some(Refused::Name)), ("vec3", "xyz", Some(Refused::Name))] {
        let pixel = format!("void main() {{ {kind} a = gl_FragCoord.{picked}; gl_FragColor = vec4(1.0); }}");
        assert_eq!(pair(drawn, &pixel).err(), answer, "{picked}");
    }
    let whole = "void main() { gl_FragColor = gl_FragCoord; }";
    assert_eq!(pair(drawn, whole).err(), Some(Refused::Name));
}

/// `texture2DProj` の座標は `vec3` か `vec4`。二度読む式に利用者の関数は書けない。
#[test]
fn projected_coordinates_are_three_or_four() {
    let drawn = "void main() { gl_Position = ftransform(); }";
    for (coordinates, answer) in [("vec3(1.0)", None), ("vec4(1.0)", None), ("vec2(1.0)", Some(Refused::Invalid)), ("made()", Some(Refused::Syntax))] {
        let pixel = format!("uniform sampler2D s;\nvec3 made() {{ return vec3(1.0); }}\nvoid main() {{ gl_FragColor = texture2DProj(s, {coordinates}); }}");
        assert_eq!(pair(drawn, &pixel).err(), answer, "{coordinates}");
    }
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

/// 列と行が 2 から 4 の行列の型。
fn matrix() -> impl Strategy<Value = Kind> {
    (2u8..=4, 2u8..=4).prop_filter_map("matrix", |(columns, rows)| Kind::matrix(columns, rows))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 行列の組み立て (大きさを変えた写しも) と、行列・ベクトルの積は、大きさが合えば命令になり、合わなければ失敗する。
    #[test]
    fn matrices_of_every_size_are_built(made in matrix(), other in matrix(), from_matrix in any::<bool>(), before in any::<bool>(), size in 2u8..=4) {
        let (columns, rows) = made.shape().unwrap();
        prop_assert_eq!(made.components(), columns.saturating_mul(rows));
        prop_assert_eq!(made.registers(), columns);
        let (across, down) = other.shape().unwrap();
        let argument = if from_matrix { format!("mat{across}x{down}(2.0)") } else { "0.5".to_owned() };
        // `m * v` は v が列の数の大きさで答えが行の数、`v * m` はその逆。
        let (needed, answered) = if before { (rows, columns) } else { (columns, rows) };
        let vector = format!("vec{size}(1.0)");
        let product = if before { format!("{vector} * m") } else { format!("m * {vector}") };
        let text = format!("#version 120\nvarying mat{columns}x{rows} v; void main() {{ mat{columns}x{rows} m = mat{columns}x{rows}({argument}) + v; vec{answered} p = {product}; gl_FragColor = vec4(p.x); }}");
        let linked = pair(&format!("#version 120\nvarying mat{columns}x{rows} v; void main() {{ v = mat{columns}x{rows}(1.0); gl_Position = ftransform(); }}"), &text);
        if size == needed {
            prop_assert_eq!(linked.and_then(Linked::build).map(drop), Ok(()), "{}", text);
        } else {
            prop_assert_eq!(linked.map(drop), Err(Refused::Invalid), "{}", text);
        }
    }

    /// 積は左の列の数と右の行の数が同じ行列どうしだけが命令になる。
    #[test]
    fn matrices_multiply_when_they_meet(left in matrix(), right in matrix()) {
        let (columns, rows) = left.shape().unwrap();
        let (across, down) = right.shape().unwrap();
        let text = format!("#version 120\nuniform mat{columns}x{rows} a; uniform mat{across}x{down} b; void main() {{ mat{across}x{rows} p = a * b; p = outerProduct(vec{rows}(1.0), vec{across}(1.0)); mat{rows}x{across} t = transpose(p); gl_FragColor = vec4(t[0].x, p[0].x, matrixCompMult(a, a)[1].x, 1.0); }}");
        let linked = pair("void main() { gl_Position = ftransform(); }", &text);
        if columns == down {
            prop_assert_eq!(linked.and_then(Linked::build).map(drop), Ok(()), "{}", text);
        } else {
            prop_assert_eq!(linked.map(drop), Err(Refused::Invalid), "{}", text);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// 書かれた番号は範囲の中だけが読め、変わる番号で読み書きする組は命令になる。
    #[test]
    fn elements_are_read_and_written(length in 1u8..8, at in 0u8..10) {
        let text = format!("uniform float n; void main() {{ float a[{length}]; a[0] = 1.0; a[int(n)] += 0.5; gl_FragColor = vec4(a[{at}], a[int(n)], 0.0, 1.0); }}");
        let linked = pair("void main() { gl_Position = ftransform(); }", &text);
        if at < length {
            prop_assert_eq!(linked.and_then(Linked::build).map(drop), Ok(()), "{}", text);
        } else {
            prop_assert_eq!(linked.map(drop), Err(Refused::Invalid), "{}", text);
        }
    }
}

/// 画素の段の一つの式の `float` への代入が、命令になるか。
fn lowers(expression: &str) -> Result<(), Refused> {
    let fragment = format!("#version 120\nuniform float f; uniform vec2 two; uniform vec3 three; uniform vec4 four; uniform mat3 m; void main() {{ gl_FragColor = vec4({expression}); }}");
    pair("void main() { gl_Position = ftransform(); }", &fragment).and_then(Linked::build).map(drop)
}

#[test]
fn builtins_are_built() {
    let mut failed = Vec::new();
    for name in ["radians", "degrees", "sin", "cos", "tan", "asin", "acos", "atan", "exp", "log", "exp2", "log2", "sqrt", "inversesqrt", "abs", "sign", "floor", "ceil", "fract", "normalize", "length"] {
        for argument in ["f", "two", "three", "four"] {
            let spread = if argument == "three" && name != "length" { format!("{name}({argument}), 1.0") } else if argument == "two" && name != "length" { format!("{name}({argument}), 0.0, 1.0") } else { format!("{name}({argument})") };
            failed.extend(lowers(&spread).err().map(|why| format!("{name}({argument}): {why:?}")));
        }
    }
    for call in [
        "atan(f, f)", "pow(four, four)", "mod(four, four)", "mod(four, f)", "min(four, four)", "min(four, 1)", "max(four, f)", "clamp(four, four, four)", "clamp(four, f, 1.0)",
        "mix(four, four, four)", "mix(four, four, f)", "step(four, four)", "step(f, four)", "smoothstep(four, four, four)", "smoothstep(0, 1, four)", "distance(four, four)", "dot(three, three)",
        "reflect(four, four)", "faceforward(four, four, four)", "refract(four, four, f)", "cross(three, three), 1.0", "matrixCompMult(m, m) * three, 1.0",
    ] {
        failed.extend(lowers(call).err().map(|why| format!("{call}: {why:?}")));
    }
    assert_eq!(failed, Vec::<String>::new());
}

#[test]
fn directives_are_read_before_the_declarations() {
    let read_one = |text: &str| read(Stage::Fragment, text.as_bytes()).err();
    for text in [
        "#define ONE 1.0\nvoid main() { gl_FragColor = vec4(ONE); }",
        "// a\n/* b\n */ #version 120\n#if __VERSION__ != 120\nbroken\n#endif\nvoid main() { float a = 1; }",
        "#\n#if 0\n#version 130\n@@@ $$$\n#endif\n#pragma optimize(off)\n#extension GL_NOPE_nope : enable\nvoid main() {}",
        "#define A \\\n 1.0\nvoid main() { float a__b = A; /* #error */ }",
    ] {
        assert_eq!(read_one(text), None, "{text}");
    }
    for (text, refused) in [
        ("#error stop\nvoid main() {}", Refused::Invalid),
        ("#frobnicate\nvoid main() {}", Refused::Invalid),
        ("#include <a>\nvoid main() {}", Refused::Invalid),
        ("void main() {}\n#version 110\n", Refused::Invalid),
        ("#extension all : require\nvoid main() {}", Refused::Invalid),
        ("#if 1\nvoid main() {}", Refused::Invalid),
        ("#endif\nvoid main() {}", Refused::Invalid),
        ("#extension GL_NOPE_nope : require\nvoid main() {}", Refused::Directive),
        ("#ifdef GL_ES\n#endif\nvoid main() {}", Refused::Name),
        ("#define S(x) #x\nvoid main() {}", Refused::Directive),
        ("#define A 1\n#define A 2\nvoid main() {}", Refused::Directive),
    ] {
        assert_eq!(read_one(text), Some(refused), "{text}");
    }
}

proptest! {
    /// どんなコメントを挟んでも、読んだシェーダーは変わらない。
    #[test]
    fn comments_are_blanks(comment in "[a-z #*\"']{0,12}", at in 0usize..6) {
        let words = ["void", "main", "(", ")", "{", "}"];
        let mut text = String::from("#version 110\n");
        for (number, word) in words.iter().enumerate() {
            if number == at {
                text.push_str(&format!("/*{}*/ // {comment}\n", comment.replace("*/", "")));
            }
            text.push_str(word);
            text.push(' ');
        }
        prop_assert_eq!(read(Stage::Fragment, text.as_bytes()), read(Stage::Fragment, b"void main() {}"));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// 配列は要素ごとに一つの場所を持ち、要素は型の数のレジスタを使う。
    #[test]
    fn uniform_arrays_take_a_place_for_each_element(matrices in 2u16..6, numbers in 2u16..6) {
        let vertex = format!("uniform mat2 m[{matrices}]; uniform float w[{numbers}]; void main() {{ gl_Position = vec4(m[1] * vec2(w[1]), 0.0, 1.0); }}");
        let linked = pair(&vertex, "uniform vec4 c; void main() { gl_FragColor = c; }").unwrap();
        let taken: Vec<_> = linked.uniforms.iter().map(|uniform| (uniform.places(), uniform.registers())).collect();
        let [matrices, numbers] = [matrices, numbers].map(usize::from);
        prop_assert_eq!(taken, vec![(matrices, matrices.saturating_mul(2)), (numbers, numbers), (1, 1)]);
        builds(&linked);
    }
}

#[test]
fn samplers_are_only_the_arguments_of_texture2d() {
    for (text, refused) in [
        ("uniform sampler2D s; void main() { gl_FragColor = texture2D(s, 1.0); }", Refused::Invalid),
        ("uniform sampler2D s; void main() { gl_FragColor = vec4(s); }", Refused::Syntax),
        ("uniform sampler2D s; void main() { s = s; }", Refused::Invalid),
        ("uniform sampler2D s[2]; void main() {}", Refused::Type),
    ] {
        assert_eq!(read(Stage::Fragment, text.as_bytes()).err(), Some(refused), "{text}");
    }
    let linked = pair("void main() { gl_Position = gl_Vertex; }", "uniform vec4 a; uniform sampler2D s; uniform sampler2D t; void main() { gl_FragColor = texture2D(t, a.xy) + texture2D(s, a.zw); }").unwrap();
    builds(&linked);
}

/// ベクトルの型の名前と、成分の型と数。
fn vector() -> impl Strategy<Value = (&'static str, Kind, u8)> {
    let named = [("vec", Kind::Float), ("ivec", Kind::Int), ("bvec", Kind::Bool)];
    (prop::sample::select(named.to_vec()), 2u8..=4).prop_map(|((name, base), size)| (name, base, size))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// 成分の型が何のベクトルも、比べた答えは同じ長さの `bvec` で、命令になる。大小は `bvec` を受けない。
    #[test]
    fn vectors_of_every_base_are_compared((name, base, size) in vector(), comparison in prop::sample::select(crate::relational::COMPARISONS.to_vec())) {
        let (called, _) = comparison;
        let kind = Kind::sized(base, usize::from(size)).unwrap();
        prop_assert_eq!((kind.base(), kind.components()), (base, size));
        let held = format!("{name}{size}");
        let text = format!("void main() {{ bvec{size} answer = {called}({held}(1), {held}(0)); gl_FragColor = vec4(any(answer) ? 1.0 : 0.0, all(not(answer)) ? 1.0 : 0.0, float({held}(1).x), 1.0); }}");
        let linked = pair("void main() { gl_Position = gl_Vertex; }", &text);
        if base != Kind::Bool || matches!(called, "equal" | "notEqual") {
            prop_assert_eq!(linked.and_then(Linked::build).map(drop), Ok(()), "{}", text);
        } else {
            prop_assert_eq!(linked.map(drop), Err(Refused::Invalid), "{}", text);
        }
    }
}
