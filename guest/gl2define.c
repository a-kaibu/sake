/*
 * GLSL の前処理の指令。マクロと条件の指令を使った画素の段が描く色と、指令の誤りのコンパイルの成否を確かめる。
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
    {"macros",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#define ONE 1.0\n#define HALF(x) ((x) * 0.5)\n#define BOTH vec2(HALF(0.4), ONE)\nvoid main() {\ngl_FragColor = vec4(BOTH, HALF(ONE - 0.2), 1.0);\n}\n"},
    {"branches",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#define PICK 2\n#if PICK == 1\n#define RED 0.2\n#elif PICK == 2\n#define RED 0.4\n#else\n#define RED 0.6\n#endif\n#ifndef PICK\n#define GREEN 0.2\n#else\n#define GREEN 0.8\n#endif\n#undef PICK\n#ifdef PICK\n#define BLUE 0.2\n#else\n#define BLUE 0.6\n#endif\nvoid main() {\ngl_FragColor = vec4(RED, GREEN, BLUE, 1.0);\n}\n"},
    {"numbered",
     "void main() { gl_Position = gl_Vertex; }\n",
     "// first\n/* second\n   third */\nvoid main() {\nfloat a = float(__LINE__) * 0.12;\ngl_FragColor = vec4(a, float(__VERSION__) / 550.0, 0.0, 1.0);\n}\n"},
    {"newer",
     "void main() { gl_Position = gl_Vertex; }\n",
     "/* comment */ #version 120\n#if __VERSION__ == 120\n#define RED 0.8\n#endif\nvoid main() {\nfloat one = 1; gl_FragColor = vec4(RED, one * 0.2, 0.0, 1.0);\n}\n"},
    {"continued",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#define SUM(a, b) \\\n    ((a) + \\\n     (b))\nvoid main() {\nfloat a__b = SUM(0.2, 0.4); gl_FragColor = vec4(a__b, SUM(0.4, 0.4), 0.0, 1.0);\n}\n"},
};

struct source {
    const char *name;
    const char *text;
};

static const struct source COMPILED[] = {
    {"null directive",
     "#\nvoid main() { gl_FragColor = vec4(1.0); }"},
    {"pragma",
     "#pragma optimize(off)\n#pragma nope\nvoid main() { gl_FragColor = vec4(1.0); }"},
    {"warned extension",
     "#extension GL_NOPE_nope : warn\nvoid main() { gl_FragColor = vec4(1.0); }"},
    {"require all",
     "#extension all : require\nvoid main() { gl_FragColor = vec4(1.0); }"},
    {"stopped",
     "#error stop\nvoid main() { gl_FragColor = vec4(1.0); }"},
    {"skipped stop",
     "#if 0\n#error stop\n#frobnicate\n#endif\nvoid main() { gl_FragColor = vec4(1.0); }"},
    {"include",
     "#include <nope>\nvoid main() { gl_FragColor = vec4(1.0); }"},
    {"unknown",
     "#frobnicate\nvoid main() { gl_FragColor = vec4(1.0); }"},
    {"late version",
     "void main() { gl_FragColor = vec4(1.0); }\n#version 110\n"},
    {"version after define",
     "#define A 1\n#version 110\nvoid main() { gl_FragColor = vec4(1.0); }"},
    {"open condition",
     "#if 1\nvoid main() { gl_FragColor = vec4(1.0); }"},
    {"lone end",
     "#endif\nvoid main() { gl_FragColor = vec4(1.0); }"},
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
    put("gl2define: exit\r\n");
    ExitProcess(42);
}
