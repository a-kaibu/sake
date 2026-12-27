/*
 * GLSL の利用者の関数。引数の渡し方と多重定義、呼び出しが描く色と、コンパイルとリンクの成否を確かめる。
 * Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

struct pair {
    const char *name;
    const char *vertex;
    const char *fragment;
};

static const struct pair DRAWN[] = {
    {"nested",
     "void main() { gl_Position = gl_Vertex; }\n",
     "float twice(float x) { return x * 2.0; }\nfloat sum(float a, float b) { return a + b; }\nvoid main() {\ngl_FragColor = vec4(twice(0.1), sum(0.2, twice(0.2)), 0.8, 1.0);\n}\n"},
    {"passed",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void give(in float x, out float y, inout float z) { y = x; z = z + x; }\nvoid pair(out vec2 p) { p = vec2(0.0, 0.8); }\nvoid main() {\nfloat a = 0.0; float b = 0.2; vec4 c = vec4(0.0, 0.0, 0.0, 1.0); give(0.4, a, b); pair(c.xy); gl_FragColor = vec4(a, b, c.y, 1.0);\n}\n"},
    {"overloaded",
     "void main() { gl_Position = gl_Vertex; }\n",
     "float pick(float x) { return x; }\nfloat pick(vec2 x) { return x.y; }\nfloat pick(vec3 x) { return x.z; }\nvoid main() {\ngl_FragColor = vec4(pick(0.2), pick(vec2(0.2, 0.6)), pick(vec3(0.0, 0.0, 0.8)), 1.0);\n}\n"},
    {"written inside",
     "varying float shade;\nvoid place(float level) { shade = level; gl_Position = gl_Vertex; return; }\nvoid main() { place(0.6); }\n",
     "varying float shade;\nuniform float unset;\nvoid paint() { gl_FragColor = vec4(shade, unset, 0.2, 1.0); }\nvoid main() {\npaint(); return; gl_FragColor = vec4(0.0);\n}\n"},
    {"prototyped",
     "void main() { gl_Position = gl_Vertex; }\n",
     "uniform float held;\nfloat later(float);\nfloat shadowed() { float held = 0.6; return held; }\nvoid main() {\nfloat a = 0.4; gl_FragColor = vec4(later(a), shadowed(), 1.0, 1.0);\n}\nfloat later(float x) { return x * 0.5; }\n"},
    {"once",
     "void main() { gl_Position = gl_Vertex; }\n",
     "float bump(inout float n) { n = n + 0.2; return n; }\nvoid main() {\nfloat n = 0.2; float a = mod(bump(n), 1.0); mat2 m = mat2(bump(n)); vec2 b = m * vec2(1.0, 0.0); gl_FragColor = vec4(a, b.x, n, 1.0);\n}\n"},
    {"converted",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nfloat halved(float x) { return x * 0.4; }\nfloat one() { return 1.0; }\nvoid main() {\ngl_FragColor = vec4(halved(1), one() * 0.2, 0.0, 1.0);\n}\n"},
};

struct source {
    const char *name;
    const char *text;
};

static const struct source COMPILED[] = {
    {"recursion",
     "float f(float x) { return f(x); }\nvoid main() { float a = f(1.0); gl_FragColor = vec4(1.0); }"},
    {"mutual",
     "float g(float x);\nfloat f(float x) { return g(x); }\nfloat g(float x) { return f(x); }\nvoid main() {  gl_FragColor = vec4(1.0); }"},
    {"called early",
     "void main() { gl_FragColor = vec4(g()); }\nfloat g() { return 1.0; }"},
    {"prototype undefined",
     "float g();\nvoid main() { float a = g(); gl_FragColor = vec4(1.0); }"},
    {"return type apart",
     "float f() { return 1.0; }\nvec2 f() { return vec2(1.0); }\nvoid main() {  gl_FragColor = vec4(1.0); }"},
    {"defined twice",
     "void f() {}\nvoid f() {}\nvoid main() {  gl_FragColor = vec4(1.0); }"},
    {"nothing returned",
     "float f() { }\nvoid main() { float a = f(); gl_FragColor = vec4(1.0); }"},
    {"integer passed",
     "float f(float x) { return x; }\nvoid main() { float a = f(1); gl_FragColor = vec4(1.0); }"},
    {"integer passed 120",
     "#version 120\nfloat f(float x) { return x; }\nvoid main() { float a = f(1); gl_FragColor = vec4(1.0); }"},
    {"integer returned",
     "float f() { return 1; }\nvoid main() {  gl_FragColor = vec4(1.0); }"},
    {"integer returned 120",
     "#version 120\nfloat f() { return 1; }\nvoid main() {  gl_FragColor = vec4(1.0); }"},
    {"literal for out",
     "void f(out float x) { x = 1.0; }\nvoid main() { f(1.0); gl_FragColor = vec4(1.0); }"},
    {"uniform for out",
     "uniform float u;\nvoid f(inout float x) { x = 1.0; }\nvoid main() { f(u); gl_FragColor = vec4(1.0); }"},
    {"constant written",
     "void f(const float x) { x = 1.0; }\nvoid main() {  gl_FragColor = vec4(1.0); }"},
    {"nothing as a value",
     "void f() {}\nvoid main() { float a = f(); gl_FragColor = vec4(1.0); }"},
    {"value from void",
     "void f() { return 1.0; }\nvoid main() {  gl_FragColor = vec4(1.0); }"},
    {"empty return",
     "float f() { return; }\nvoid main() {  gl_FragColor = vec4(1.0); }"},
    {"parameter again",
     "void f(float x) { float x = 1.0; }\nvoid main() {  gl_FragColor = vec4(1.0); }"},
    {"wrong count",
     "void f(float x) {}\nvoid main() { f(); gl_FragColor = vec4(1.0); }"},
    {"reserved name",
     "float half(float x) { return x; }\nvoid main() {  gl_FragColor = vec4(1.0); }"},
};

static const char *const UNDEFINED = "float g();\nvoid main() { float a = g(); gl_FragColor = vec4(1.0); }";

static DWORD built(const char *vertex, const char *fragment) {
    DWORD program = create_program();
    DWORD first = create_shader(VERTEX_SHADER);
    DWORD second = create_shader(FRAGMENT_SHADER);
    source_of(first, 1, &vertex, 0);
    source_of(second, 1, &fragment, 0);
    compile_shader(first);
    compile_shader(second);
    attach_shader(program, first);
    attach_shader(program, second);
    link_program(program);
    program_is("link status", program, LINK_STATUS);
    return program;
}

static void pixel(const char *name, int x, int y) {
    static DWORD seen;
    glReadPixels(x, y, 1, 1, 0x1908, 0x1401, &seen);
    value(name, seen & 0x00FFFFFFu);
}

static void square(void) {
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glVertex2f(-0.5f, -0.5f);
    glVertex2f(0.5f, -0.5f);
    glVertex2f(0.5f, 0.5f);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
}

static void compiled(const struct source *source) {
    DWORD shader = create_shader(FRAGMENT_SHADER);
    source_of(shader, 1, &source->text, 0);
    compile_shader(shader);
    shader_is(source->name, shader, COMPILE_STATUS);
    delete_shader(shader);
}

static void seen(void) {
    square();
    value("drawn", 0);
    pixel("center", 32, 32);
    pixel("inside", 17, 17);
    pixel("moved", 47, 32);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    gl_class("gl2", 0x20u);
    window = gl_window("gl2");
    dc = GetDC(window);
    for (i = 0; i < (int)sizeof want; i++) {
        ((volatile BYTE *)&want)[i] = 0;
    }
    want.size = sizeof want;
    want.version = 1;
    want.flags = PFD_SUPPORT_OPENGL | PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER;
    want.color_bits = 32;
    line("format", SetPixelFormat(dc, ChoosePixelFormat(dc, &want), &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    if (find()) {
        glViewport(0, 0, 64, 64);
        for (i = 0; i < (int)(sizeof COMPILED / sizeof *COMPILED); i++) {
            compiled(&COMPILED[i]);
        }
        for (i = 0; i < (int)(sizeof DRAWN / sizeof *DRAWN); i++) {
            line(DRAWN[i].name, 1);
            use_program(built(DRAWN[i].vertex, DRAWN[i].fragment));
            seen();
        }
        line("undefined", 1);
        built(DRAWN[0].vertex, UNDEFINED);
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2function: exit\r\n");
    ExitProcess(42);
}
