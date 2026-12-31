/*
 * GLSL の固定の名前の gl_FragCoord・gl_FrontFacing・gl_FragData[0]。割る数の違う角の形を、向きを変えて描き、
 * 画素の位置と奥行きと割る数の逆数を下の桁まで色に出す。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

#define SPREAD "vec4 spread(float v) { return vec4(fract(v), fract(v * 256.0), fract(v * 65536.0), 1.0); }\n"
#define PLACED "void main() { gl_Position = gl_Vertex; }\n"

struct pair {
    const char *name;
    const char *vertex;
    const char *fragment;
};

static const struct pair DRAWN[] = {
    {"window", PLACED, "void main() { gl_FragColor = vec4(gl_FragCoord.x / 128.0, gl_FragCoord.y / 128.0, gl_FragCoord.z, 1.0); }\n"},
    {"depth", PLACED, SPREAD "void main() { gl_FragColor = spread(gl_FragCoord.z); }\n"},
    {"inverse", PLACED, SPREAD "void main() { gl_FragColor = spread(gl_FragCoord.w); }\n"},
    {"facing", PLACED, "void main() { gl_FragColor = gl_FrontFacing ? vec4(0.2, 1.0, 0.0, 1.0) : vec4(0.6, 0.0, 1.0, 1.0); }\n"},
    {"data", PLACED, "void main() { gl_FragData[0] = vec4(0.25, 0.5, 0.75, 1.0); }\n"},
};

/* 四つの角の位置 (割る数を掛ける前は窓の中の平らな四角)。 */
static const float CORNERS[4][4] = {
    {-0.7f, -0.6f, -0.5f, 1.0f}, {1.6f, -1.4f, 0.4f, 2.0f}, {2.4f, 2.1f, 1.8f, 3.0f}, {-1.3f, 1.6f, 0.2f, 2.0f},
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

static void shape(int backward) {
    int i;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    for (i = 0; i < 4; i++) {
        const float *at = CORNERS[backward ? 3 - i : i];
        glVertex4f(at[0], at[1], at[2], at[3]);
    }
    glEnd();
}

static void seen(int backward) {
    static const int AT[5][2] = {{14, 16}, {32, 32}, {47, 20}, {45, 50}, {18, 44}};
    int k;
    shape(backward);
    value("drawn", (DWORD)backward);
    for (k = 0; k < 5; k++) {
        pixel("seen", AT[k][0], AT[k][1]);
    }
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
        for (i = 0; i < (int)(sizeof DRAWN / sizeof *DRAWN); i++) {
            line(DRAWN[i].name, 1);
            use_program(built(DRAWN[i].vertex, DRAWN[i].fragment));
            seen(0);
            seen(1);
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2coord: exit\r\n");
    ExitProcess(42);
}
