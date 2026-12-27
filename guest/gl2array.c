/*
 * GLSL の配列。要素の読み書き、変わる番号、引数への受け渡し、コンパイルの成否を確かめる。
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
    {"written",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nfloat a[4]; for (int i = 0; i < 4; i++) a[i] = float(i) * 0.2; int k = 2; a[k] += 0.4; a[k + 1]++; gl_FragColor = vec4(a[1], a[k], a[3] - 1.0, 1.0);\n}\n"},
    {"constant",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nfloat a[3]; a[0] = 0.2; a[1] = 0.4; a[2] = 0.6; int i = 0; while (i < 1) i++; a[i] = 1.0; gl_FragColor = vec4(a[0], a[i], a[2], 1.0);\n}\n"},
    {"global",
     "void main() { gl_Position = gl_Vertex; }\n",
     "float w[3];\nint n[2], count;\nfloat total() { float t = 0.0; for (int i = 0; i < 3; i++) t += w[i]; return t; }\nvoid main() {\nw[0] = 0.2; w[1] = 0.2; w[2] = 0.4; n[1] = 2; count = n[1]; gl_FragColor = vec4(total(), w[count], float(n[0]) + 0.6, 1.0);\n}\n"},
    {"parts",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nvec2 v[3]; for (int i = 0; i < 3; i++) v[i] = vec2(float(i) * 0.2, 0.2); int j = 1; v[j].y = 0.8; v[2].yx += vec2(0.4, 0.2); bool b[2]; b[1] = true; gl_FragColor = vec4(v[j].y, v[2].x, b[0] ? 0.0 : v[2].y, b[j] ? 1.0 : 0.0);\n}\n"},
    {"given",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void set(out float x, float y) { x = y; }\nvoid more(inout vec4 c) { c += vec4(0.2); }\nvoid main() {\nfloat a[3]; int i = 1; set(a[0], 0.4); set(a[i], 0.6); vec4 c[2]; c[i] = vec4(0.0, 0.2, 0.4, 0.6); more(c[i]); gl_FragColor = vec4(a[0], a[i], c[1].b, 1.0);\n}\n"},
    {"counted",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nvoid main() {\nmat2 m[2]; m[0] = mat2(0.2); m[1] = mat2(0.4); float a[5]; for (int i = 0; i < a.length(); i++) a[i] = float(i) * 0.2; vec2 p = m[1] * vec2(1.0, 2.0); gl_FragColor = vec4(p, a[4], 1.0);\n}\n"},
};

struct source {
    const char *name;
    const char *text;
};

static const struct source COMPILED[] = {
    {"past the end",
     "void main() { float a[2]; a[2] = 1.0; gl_FragColor = vec4(1.0); }"},
    {"before the start",
     "void main() { float a[2]; gl_FragColor = vec4(a[-1]); }"},
    {"no elements",
     "void main() { float a[0]; gl_FragColor = vec4(1.0); }"},
    {"float size",
     "void main() { float a[2.0]; gl_FragColor = vec4(1.0); }"},
    {"float index",
     "void main() { float a[2]; gl_FragColor = vec4(a[1.0]); }"},
    {"same name",
     "void main() { float a[2]; float a; gl_FragColor = vec4(1.0); }"},
    {"length 110",
     "void main() { float a[2]; gl_FragColor = vec4(float(a.length())); }"},
    {"length 120",
     "#version 120\nvoid main() { float a[2]; gl_FragColor = vec4(float(a.length())); }"},
    {"initializer 110",
     "void main() { float a[2] = 1.0; gl_FragColor = vec4(1.0); }"},
    {"const without value",
     "#version 120\nvoid main() { const float a[2]; gl_FragColor = vec4(1.0); }"},
    {"attribute array",
     "attribute float x[2]; void main() { gl_FragColor = vec4(1.0); }"},
    {"element of constant",
     "void main() { float a[2]; a[0].x = 1.0; gl_FragColor = vec4(1.0); }"},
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
    put("gl2array: exit\r\n");
    ExitProcess(42);
}
