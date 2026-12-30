/*
 * GLSL の sin と cos と tan が描く色。値の下の桁まで色に出し、頂点の段と画素の段、ベクトルと定数の引数を確かめる。
 * Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

/* 答えの小数の部分を 8 ビットずつ三つの色に出す。 */
#define SPREAD "vec4 spread(float v) { return vec4(fract(v), fract(v * 256.0), fract(v * 65536.0), 1.0); }\n"
#define PLACED "void main() { gl_Position = gl_Vertex; }\n"

struct pair {
    const char *name;
    const char *vertex;
    const char *fragment;
};

static const struct pair DRAWN[] = {
    {"sine", PLACED, "uniform float a;\n" SPREAD "void main() { gl_FragColor = spread(sin(a)); }\n"},
    {"cosine", PLACED, "uniform float a;\n" SPREAD "void main() { gl_FragColor = spread(cos(a)); }\n"},
    {"tangent", PLACED, "uniform float a;\n" SPREAD "void main() { gl_FragColor = spread(tan(a)); }\n"},
    {"vector", PLACED, "uniform float a;\n" SPREAD "void main() { vec3 v = sin(vec3(a, a * 2.0, a * 3.0)) + cos(vec3(a, a * 4.0, a * 5.0)); gl_FragColor = spread(v.x + v.y * 0.25 + v.z * 0.125); }\n"},
    {"vertex", "uniform float a; varying float v;\nvoid main() { v = sin(a); gl_Position = gl_Vertex; }\n",
     "varying float v;\n" SPREAD "void main() { gl_FragColor = spread(v); }\n"},
    {"constants", PLACED, SPREAD "void main() { gl_FragColor = spread(sin(0.3926) + cos(1.9634) * 0.5 + tan(0.7853) * 0.25); }\n"},
};

/* 1/32 周の点の直前と直後、大きい角、負の角、0。 */
static const float ANGLES[] = {
    0.0f, 0.1963f, 0.3926f, 0.3928f, 0.7853f, 1.178f, 1.5707f, 1.9634f, 2.7488f, 3.1415f, 3.9269f, 4.7123f,
    5.4977f, 6.2831f, -0.3926f, -2.0f, 1.0f, 100.0f, 1000.5f, 65536.25f, 0.0001f,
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

static void seen(void) {
    square();
    value("drawn", 0);
    pixel("center", 32, 32);
}

typedef void(WINAPI *uniform_one)(int location, float x);
typedef int(WINAPI *locating)(DWORD program, const char *name);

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
        uniform_one uniform1f = (uniform_one)wglGetProcAddress("glUniform1f");
        locating location_of = (locating)wglGetProcAddress("glGetUniformLocation");
        line("uniforms", uniform1f != NULL && location_of != NULL);
        for (i = 0; i < (int)(sizeof DRAWN / sizeof *DRAWN); i++) {
            DWORD program = built(DRAWN[i].vertex, DRAWN[i].fragment);
            int at = location_of(program, "a");
            int k;
            line(DRAWN[i].name, 1);
            use_program(program);
            for (k = 0; k < (int)(sizeof ANGLES / sizeof *ANGLES); k++) {
                uniform1f(at, ANGLES[k]);
                seen();
                if (at < 0) {
                    break;
                }
            }
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2wave: exit\r\n");
    ExitProcess(42);
}
