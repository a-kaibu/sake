use crate::{Refused, Stage, read};

#[test]
fn reading_before_writing_is_refused() {
    for (body, refused) in [
        ("float a; float b = a;", true),
        ("float a; if (gl_Vertex.x > 0.0) { a = 1.0; } float b = a;", true),
        ("float a; if (gl_Vertex.x > 0.0) { a = 1.0; } else { a = 2.0; } float b = a;", false),
        ("vec3 a; a.x = 1.0; float b = a.x;", false),
        ("vec3 a; a.x = 1.0; vec3 b = a;", true),
        ("float a; for (int i = 0; i < 2; i++) { a += 1.0; }", true),
        ("float a = 0.0; for (int i = 0; i < 2; i++) { a += 1.0; }", false),
        ("float a; set(a); float b = a;", false),
        ("float a; keep(a);", true),
        ("float a[2]; float b = a[0];", true),
        ("float a[2]; for (int i = 0; i < 2; i++) { a[i] = 1.0; } float b = a[0];", false),
        ("int a; int b = a;", false),
        ("int a; if (gl_Vertex.x > 0.0) { a = 1; } int b = a;", true),
        ("g = 1.0; use_it();", false),
        ("use_it();", true),
    ] {
        let source = format!("float g;\nvoid set(out float x) {{ x = 1.0; }}\nvoid keep(inout float x) {{}}\nvoid use_it() {{ float c = g; }}\nvoid main() {{ {body} gl_Position = vec4(0.0); }}");
        assert_eq!(read(Stage::Vertex, source.as_bytes()).err(), refused.then_some(Refused::Unassigned), "{body}");
    }
}
