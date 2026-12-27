/*
 * GLSL の繰り返しと break・continue・途中の return。画素ごとに分かれる形を含めて、描く色とコンパイルの成否を確かめる。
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
    {"counted",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nfloat a = 0.0; for (int i = 0; i < 4; i++) a += 0.1; float b = 0.0; for (float x = 0.0; x < 1.0; x += 0.25) { b += 0.2; } int k = 0; for (; k < 3;) ++k; gl_FragColor = vec4(a, b, float(k) * 0.2, 1.0);\n}\n"},
    {"left",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nfloat a = 0.0; int i = 0; while (true) { i++; if (i == 2) continue; if (i > 4) break; a += 0.2; } float b = 0.0; for (int j = 0; j < 10; j++) { if (j == 3) break; b += 0.2; } float g = 0.0; for (int j = 0; j < 5; j++) { if (j < 3) continue; g += 0.4; } gl_FragColor = vec4(a, b, g, 1.0);\n}\n"},
    {"after",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nint i = 0; float a = 0.0; do { i++; if (i == 1) continue; a += 0.2; } while (i < 3); float b = 0.0; do b += 0.6; while (false); float n = 0.0; for (int j = 0; j < 3; j++) { for (int k = 0; k < 3; k++) { if (k > j) break; n += 0.1; } } gl_FragColor = vec4(a, b, n, 1.0);\n}\n"},
    {"apart",
     "varying vec2 at;\nvoid main() { at = gl_Vertex.xy; gl_Position = gl_Vertex; }\n",
     "varying vec2 at;\nfloat first(float x) { for (int i = 0; i < 4; i++) { if (x < float(i) * 0.25 - 0.25) return float(i) * 0.2; } return 1.0; }\nvoid main() {\nfloat a = 0.0; for (int i = 0; i < 8; i++) { if (at.x < 0.0 && i == 2) break; if (at.y < 0.0 && i < 4) continue; a += 0.1; } gl_FragColor = vec4(a, first(at.x), 0.2, 1.0);\n}\n"},
    {"called",
     "void main() { gl_Position = gl_Vertex; }\n",
     "bool more(inout int i) { i++; return i < 4; }\nbool below(int a, int b) { return a < b; }\nint next(int a) { return a + 1; }\nvoid main() {\nfloat n = 0.0; int i = 0; while (more(i)) n += 0.2; float m = 0.0; for (int j = 0; below(j, 3); j = next(j)) m += 0.2; gl_FragColor = vec4(n, m, float(i) * 0.2, 1.0);\n}\n"},
};

struct source {
    const char *name;
    const char *text;
};

static const struct source COMPILED[] = {
    {"break outside",
     "void main() { break; gl_FragColor = vec4(1.0); }"},
    {"continue outside",
     "void main() { if (true) continue; gl_FragColor = vec4(1.0); }"},
    {"integer while",
     "void main() { while (1) break; gl_FragColor = vec4(1.0); }"},
    {"for name again",
     "void main() { for (int i = 0; i < 2; i++) { int i = 1; } gl_FragColor = vec4(1.0); }"},
    {"while name again",
     "void main() { float a = 0.0; while (a < 1.0) { float a = 2.0; break; } gl_FragColor = vec4(1.0); }"},
    {"do name again",
     "void main() { float a = 0.0; do { float a = 2.0; } while (a > 1.0); gl_FragColor = vec4(1.0); }"},
    {"counter outside",
     "void main() { for (int i = 0; i < 2; i++) {} int j = i; gl_FragColor = vec4(1.0); }"},
    {"empty for",
     "void main() { for (;;) break; gl_FragColor = vec4(1.0); }"},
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
    put("gl2loop: exit\r\n");
    ExitProcess(42);
}
