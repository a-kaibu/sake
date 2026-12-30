/*
 * GLSL の固定の名前: 段の間の色と gl_TexCoord と gl_MultiTexCoord。平らな陰の付け方の色を決める頂点と、色の止め方も測る。
 * 有効な属性の一覧も書き出す。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const PLACED =
    "#version 120\nvarying vec4 gl_TexCoord[3];\n"
    "void main() { gl_Position = gl_Vertex; gl_FrontColor = gl_Color * 2.0; gl_TexCoord[0] = gl_MultiTexCoord0; "
    "gl_TexCoord[1] = gl_MultiTexCoord1.yxzw; gl_TexCoord[2] = vec4(0.25); }\n";
static const char *const SHADED =
    "#version 120\nvarying vec4 gl_TexCoord[3]; uniform int shown;\n"
    "void main() { if (shown == 0) { gl_FragColor = vec4(gl_Color.rgb * 0.75, 1.0); } "
    "else if (shown == 1) { gl_FragColor = vec4(gl_TexCoord[0].st, gl_TexCoord[1].s, 1.0); } "
    "else { int at = 2; gl_FragColor = vec4(gl_TexCoord[1].t, gl_TexCoord[at - 1 + 1].x, gl_Color.a, 1.0); } }\n";

/* 名前、戻り値、引数。 */
#define UNIFORMS(f)                                                                                    \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))                     \
    f(uniform1i, "glUniform1i", void, (int location, int x))                                           \
    f(multi2f, "glMultiTexCoord2f", void, (DWORD unit, float s, float t))                             \
    f(active_attribute, "glGetActiveAttrib", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name))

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

static DWORD program;

/* 角の番号 `at` の色と座標と位置。 */
static void corner(int at, float x, float y) {
    static const float COLORS[6][4] = {{1.0f, 0.0f, 0.0f, 0.2f}, {0.0f, 0.4f, 0.0f, 0.4f}, {0.0f, 0.0f, 0.3f, 0.6f},
                                       {0.25f, 0.25f, 0.0f, 0.8f}, {0.0f, 0.21f, 0.45f, 1.0f}, {0.35f, 0.0f, 0.15f, 0.1f}};
    glColor4f(COLORS[at][0], COLORS[at][1], COLORS[at][2], COLORS[at][3]);
    glTexCoord2f(0.1f * (float)at, 0.9f - 0.1f * (float)at);
    multi2f(0x84C1, 0.05f * (float)at, 0.7f);
    glVertex2f(x, y);
}

static void shape(DWORD primitive) {
    static const float STRIP[6][2] = {{-0.9f, -0.8f}, {-0.9f, 0.8f}, {-0.3f, -0.8f}, {-0.3f, 0.8f}, {0.5f, -0.8f}, {0.5f, 0.8f}};
    static const float RING[6][2] = {{-0.9f, -0.2f}, {-0.5f, -0.9f}, {0.4f, -0.8f}, {0.9f, 0.1f}, {0.3f, 0.9f}, {-0.6f, 0.7f}};
    int count = primitive == 4 ? 6 : primitive == 7 ? 4 : 6;
    int i;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(primitive);
    for (i = 0; i < count; i++) {
        if (primitive == 8 || primitive == 5) {
            corner(i, STRIP[i][0], STRIP[i][1]);
        } else if (primitive == 7) {
            static const float QUAD[4][2] = {{-0.8f, -0.8f}, {0.8f, -0.8f}, {0.8f, 0.8f}, {-0.8f, 0.8f}};
            corner(i, QUAD[i][0], QUAD[i][1]);
        } else {
            corner(i, RING[i][0], RING[i][1]);
        }
    }
    glEnd();
    value("drawn", 0);
    pixel("left", 14, 28);
    pixel("middle", 30, 40);
    pixel("right", 44, 24);
}

static void listed(void) {
    static char name[64];
    static int length;
    static int size;
    static DWORD type;
    DWORD i;
    program_is("active attributes", program, 0x8B89);
    for (i = 0; i < 4; i++) {
        active_attribute(program, i, 64, &length, &size, &type, name);
        line(name, type);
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
    if (find() && found()) {
        glViewport(0, 0, 64, 64);
        program = built(PLACED, SHADED);
        use_program(program);
        listed();
        {
            static const DWORD SHAPES[7] = {7, 4, 5, 6, 8, 9, 3};
            static const DWORD MODELS[2] = {0x1D01, 0x1D00};
            int shown, model, at;
            for (shown = 0; shown < 3; shown++) {
                uniform1i(location_of(program, "shown"), shown);
                value("shown", (DWORD)shown);
                for (model = 0; model < 2; model++) {
                    glShadeModel(MODELS[model]);
                    for (at = 0; at < (shown == 0 ? 6 : 1); at++) {
                        value("shape", SHAPES[at]);
                        shape(SHAPES[at]);
                    }
                }
            }
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2fixed: exit\r\n");
    ExitProcess(42);
}
