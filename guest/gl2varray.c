/*
 * 配列の varying。両方の段が同じ長さで宣言した配列を渡し、長さや配列かが違う組はリンクの成否を書き出す。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

/* 頂点の段と画素の段の順の組。 */
static const char *const CASES[][2] = {
    /* 繰り返しで書き、字の番号で読む。 */
    {"varying float ramp[3];\nvoid main() { for (int i = 0; i < 3; i++) { ramp[i] = gl_Vertex.x * float(i) + 0.5; } gl_Position = gl_Vertex; }\n",
     "varying float ramp[3];\nvoid main() { gl_FragColor = vec4(ramp[0], ramp[1], ramp[2], 1.0); }\n"},
    /* 二成分の配列を、両方の段で実行のときの番号で指す。 */
    {"uniform float pick;\nvarying vec2 pair[2];\nvoid main() { pair[int(pick)] = vec2(0.2, 0.4); pair[1 - int(pick)] = vec2(0.6, 0.8); gl_Position = gl_Vertex; }\n",
     "uniform float pick;\nvarying vec2 pair[2];\nvoid main() { gl_FragColor = vec4(pair[int(pick)], pair[1].x, 1.0); }\n"},
    /* 配列と他の varying の並び。書いた要素を書き足す。 */
    {"varying float before;\nvarying vec3 tone[2];\nvarying float after;\nvoid main() { before = 0.2; tone[0] = vec3(0.0, 0.2, 0.4); tone[1] = tone[0]; tone[1] += vec3(0.4); "
     "tone[1].x = 1.0; after = 0.6; gl_Position = gl_Vertex; }\n",
     "varying float before;\nvarying vec3 tone[2];\nvarying float after;\nvoid main() { gl_FragColor = vec4(before + tone[0].y, tone[1].x * after, tone[1].z, 1.0); }\n"},
    /* 長さの違う配列。 */
    {"varying float ramp[3];\nvoid main() { ramp[0] = 1.0; gl_Position = gl_Vertex; }\n",
     "varying float ramp[2];\nvoid main() { gl_FragColor = vec4(ramp[0]); }\n"},
    /* 配列でないものと配列。 */
    {"varying float ramp;\nvoid main() { ramp = 1.0; gl_Position = gl_Vertex; }\n",
     "varying float ramp[1];\nvoid main() { gl_FragColor = vec4(ramp[0]); }\n"},
};

/* 名前、戻り値、引数。 */
#define UNIFORMS(f)                                                                \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name)) \
    f(uniform1f, "glUniform1f", void, (int location, float x))

UNIFORMS(DECLARE)

#define FIND_ONE(pointer, name, result, arguments)                    \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name);    \
    line(name, pointer != NULL);                                      \
    all = all && pointer != NULL;

static int found(void) {
    int all = 1;
    UNIFORMS(FIND_ONE)
    return all;
}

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

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD program;
    int level;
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
    if (find() && found()) {
        glViewport(0, 0, 64, 64);
        for (i = 0; i < (int)(sizeof CASES / sizeof CASES[0]); i++) {
            line("case", (DWORD)i);
            program = built(CASES[i][0], CASES[i][1]);
            use_program(program);
            value("used", 0);
            for (level = 0; level < 2; level++) {
                if (location_of(program, "pick") != -1) {
                    uniform1f(location_of(program, "pick"), (float)level);
                }
                square();
                value("drawn", 0);
                pixel("center", 32, 32);
                pixel("right", 44, 32);
            }
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2varray: exit\r\n");
    ExitProcess(42);
}
