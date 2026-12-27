/*
 * GLSL の int と bool、比較と論理の演算、if と ?:、入れ子の名前、discard。描く色と、コンパイルの成否を確かめる。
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
    {"integers",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nint a = 7; int b = a / 2; b *= 2; b++; ++b; b -= 1; gl_FragColor = vec4(float(b) / 20.0, float(a / -2 + 5) * 0.2, float(int(3.9)) * 0.2, 1.0);\n}\n"},
    {"booleans",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nbool a = true, b = !a; bool c = a && !b || b; bool d = a ^^ c; gl_FragColor = vec4(float(c), float(d) + 0.2, float(bool(0.0)) + float(bool(-2.0)) * 0.4, 1.0);\n}\n"},
    {"compared",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nvec2 a = vec2(1.0, 2.0); mat2 n = mat2(1.0); float r = 0.0; if (a == vec2(1.0, 2.0)) r += 0.2; if (a != vec2(1.0, 2.0)) r += 0.4; if (n == mat2(1.0)) r += 0.4; float g = 1.0 < 2.0 ? 0.6 : 0.2; int i = 3; float b = i >= 3 ? (i <= 2 ? 0.2 : 0.8) : 0.4; gl_FragColor = vec4(r, g, b, 1.0);\n}\n"},
    {"branches",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nfloat x = 0.2; float y = 0.0; if (x > 0.5) y = 0.2; else if (x > 0.1) { float x = 0.4; y = x; } else y = 1.0; { float x = x + 0.6; y += x * 0.5; } int k; k = 2; if (k == 2) ; gl_FragColor = vec4(y, x, 0.0, 1.0);\n}\n"},
    {"returned",
     "void main() { gl_Position = gl_Vertex; }\n",
     "float step2(float v) { if (v > 0.5) { return 0.8; } return 0.4; }\nfloat pick(bool first, float a, float b) { if (first) return a; else return b; }\nvoid main() {\ngl_FragColor = vec4(step2(0.7), step2(0.3), pick(true, 0.8, 0.2), 1.0);\n}\n"},
    {"short circuit",
     "void main() { gl_Position = gl_Vertex; }\n",
     "bool bump(inout float n) { n += 0.2; return true; }\nfloat more(inout float n) { n += 0.4; return 0.8; }\nfloat less(inout float n) { n += 0.1; return 0.2; }\nvoid main() {\nfloat n = 0.0; bool a = false && bump(n); bool b = true || bump(n); bool c = true && bump(n); float x = c ? more(n) : less(n); gl_FragColor = vec4(n, x, float(a) + float(b) * 0.6, 1.0);\n}\n"},
    {"discarded",
     "varying float side;\nvoid main() { side = gl_Vertex.x; gl_Position = gl_Vertex; }\n",
     "varying float side;\nvoid main() {\nif (side < 0.0) discard; gl_FragColor = vec4(0.2, 0.4, 0.6, 1.0);\n}\n"},
    {"constants",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nconst float a = 0.2; const float b = a * 2.0 + float(1); const int n = 4; gl_FragColor = vec4(a, b - 1.0, float(n) * 0.2, 1.0);\n}\n"},
};

struct source {
    const char *name;
    const char *text;
};

static const struct source COMPILED[] = {
    {"if integer",
     "void main() { if (1) {} gl_FragColor = vec4(1.0); }"},
    {"not integer",
     "void main() { bool a = !1; gl_FragColor = vec4(1.0); }"},
    {"and float",
     "void main() { bool a = 1.0 && true; gl_FragColor = vec4(1.0); }"},
    {"less vector",
     "void main() { bool a = vec2(1.0) < vec2(2.0); gl_FragColor = vec4(1.0); }"},
    {"less mixed",
     "void main() { bool a = 1 < 2.0; gl_FragColor = vec4(1.0); }"},
    {"less mixed 120",
     "#version 120\nvoid main() { bool a = 1 < 2.0; gl_FragColor = vec4(1.0); }"},
    {"equal kinds",
     "void main() { bool a = vec2(1.0) == vec3(1.0); gl_FragColor = vec4(1.0); }"},
    {"arms apart",
     "void main() { float a = true ? 1.0 : vec2(1.0); gl_FragColor = vec4(1.0); }"},
    {"arms mixed",
     "void main() { float a = true ? 1.0 : 2; gl_FragColor = vec4(1.0); }"},
    {"arms mixed 120",
     "#version 120\nvoid main() { float a = true ? 1.0 : 2; gl_FragColor = vec4(1.0); }"},
    {"float condition",
     "void main() { float a = 1.0 ? 1.0 : 2.0; gl_FragColor = vec4(1.0); }"},
    {"boolean sum",
     "void main() { float a = float(true + true); gl_FragColor = vec4(1.0); }"},
    {"boolean negated",
     "void main() { bool a = -true; gl_FragColor = vec4(1.0); }"},
    {"integer division",
     "void main() { int a = 1 / 2; gl_FragColor = vec4(1.0); }"},
    {"float to int",
     "#version 120\nvoid main() { int a = 1.0; gl_FragColor = vec4(1.0); }"},
    {"int to bool",
     "#version 120\nvoid main() { bool a = 1; gl_FragColor = vec4(1.0); }"},
    {"increment float",
     "void main() { float a = 1.0; a++; gl_FragColor = vec4(1.0); }"},
    {"increment bool",
     "void main() { bool a = true; a++; gl_FragColor = vec4(1.0); }"},
    {"compound apart",
     "void main() { vec2 a = vec2(1.0); a += vec3(1.0); gl_FragColor = vec4(1.0); }"},
    {"compound integer",
     "void main() { float a = 1.0; a += 1; gl_FragColor = vec4(1.0); }"},
    {"const written",
     "void main() { const float a = 1.0; a = 2.0; gl_FragColor = vec4(1.0); }"},
    {"const uninitialized",
     "void main() { const float a; gl_FragColor = vec4(1.0); }"},
    {"const from variable",
     "void main() { float b = 1.0; const float a = b; gl_FragColor = vec4(1.0); }"},
    {"inner name outside",
     "void main() { { float a = 1.0; } float b = a; gl_FragColor = vec4(1.0); }"},
    {"same scope",
     "void main() { if (true) { float a = 1.0; float a = 2.0; } gl_FragColor = vec4(1.0); }"},
    {"uniform int varying",
     "varying int v;\nvoid main() {  gl_FragColor = vec4(1.0); }"},
    {"undeclared",
     "void main() { float a = missing;  gl_FragColor = vec4(1.0); }"},
    {"hex",
     "void main() { int a = 0x1F; gl_FragColor = vec4(1.0); }"},
    {"bits",
     "void main() { int a = ~1; gl_FragColor = vec4(1.0); }"},
    {"discard in function",
     "void f() { discard; }\nvoid main() { f(); gl_FragColor = vec4(1.0); }"},
};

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
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2flow: exit\r\n");
    ExitProcess(42);
}
