/*
 * 汎用の頂点属性の値と場所。glVertexAttrib の型ごとの読み方と足りない成分、glBindAttribLocation と glGetAttribLocation、
 * 番号 0 の属性が頂点を渡すことを確かめる。場所の番号は実装が決めるので、決めていないものは -1 かどうかだけを書き出す。
 * Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const TINTED = "attribute vec4 tint;\nattribute float spare;\nattribute vec2 shift;\nvarying vec4 held;\n"
    "void main() { held = tint; gl_Position = vec4(gl_Vertex.xy + shift, 0.0, 1.0); }\n";
static const char *const PLACED = "attribute vec2 place;\nattribute vec4 tint;\nvarying vec4 held;\nvoid main() { held = tint; gl_Position = vec4(place, 0.0, 1.0); }\n";
static const char *const HELD = "varying vec4 held;\nvoid main() { gl_FragColor = held; }\n";

/* 名前、戻り値、引数。 */
#define ATTRIBUTES(f)                                                                        \
    f(location_of, "glGetAttribLocation", int, (DWORD program, const char *name))             \
    f(bind, "glBindAttribLocation", void, (DWORD program, DWORD index, const char *name))     \
    f(attrib1f, "glVertexAttrib1f", void, (DWORD index, float x))                             \
    f(attrib2f, "glVertexAttrib2f", void, (DWORD index, float x, float y))                    \
    f(attrib3f, "glVertexAttrib3f", void, (DWORD index, float x, float y, float z))           \
    f(attrib4f, "glVertexAttrib4f", void, (DWORD index, float x, float y, float z, float w))  \
    f(attrib4fv, "glVertexAttrib4fv", void, (DWORD index, const float *in))                   \
    f(attrib2d, "glVertexAttrib2d", void, (DWORD index, double x, double y))                  \
    f(attrib3sv, "glVertexAttrib3sv", void, (DWORD index, const short *in))                   \
    f(attrib4sv, "glVertexAttrib4sv", void, (DWORD index, const short *in))                   \
    f(attrib4bv, "glVertexAttrib4bv", void, (DWORD index, const signed char *in))             \
    f(attrib4ubv, "glVertexAttrib4ubv", void, (DWORD index, const BYTE *in))                  \
    f(attrib4nub, "glVertexAttrib4Nub", void, (DWORD index, BYTE x, BYTE y, BYTE z, BYTE w))  \
    f(attrib4nubv, "glVertexAttrib4Nubv", void, (DWORD index, const BYTE *in))                \
    f(attrib4nbv, "glVertexAttrib4Nbv", void, (DWORD index, const signed char *in))           \
    f(attrib4nsv, "glVertexAttrib4Nsv", void, (DWORD index, const short *in))                 \
    f(attrib4niv, "glVertexAttrib4Niv", void, (DWORD index, const int *in))

ATTRIBUTES(DECLARE)
#define FIND_ONE(pointer, name, result, arguments)                    \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name);    \
    line(name, pointer != NULL);                                      \
    all = all && pointer != NULL;

static int found(void) {
    int all = 1;
    ATTRIBUTES(FIND_ONE)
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

static void seen(const char *name) {
    value(name, 0);
    square();
    value("drawn", 0);
    pixel("middle", 32, 32);
    pixel("shifted", 50, 50);
}

static void named(DWORD program) {
    value("tint", location_of(program, "tint") != -1);
    value("shift", location_of(program, "shift") != -1);
    value("apart", location_of(program, "tint") != location_of(program, "shift"));
    value("spare", location_of(program, "spare") != -1);
    value("missing", location_of(program, "missing"));
    value("builtin", location_of(program, "gl_Vertex"));
}

static void typed(int tint) {
    static const float FLOATS[4] = {0.25f, 0.5f, 0.75f, 1.0f};
    static const short SHORTS[4] = {1, 0, 1, 1};
    static const signed char BYTES[4] = {64, 32, 0, 127};
    static const BYTE UNSIGNED[4] = {1, 0, 1, 1};
    static const BYTE SCALED[4] = {10, 100, 200, 255};
    static const short WIDE[4] = {16384, 8192, 0, 32767};
    static const int LONG[4] = {1073741824, 536870912, -2147483647, 2147483647};
    attrib4f(tint, 1.0f, 0.5f, 0.25f, 1.0f);
    seen("4f");
    attrib3f(tint, 0.25f, 1.0f, 0.5f);
    seen("3f");
    attrib2f(tint, 0.5f, 0.25f);
    seen("2f");
    attrib1f(tint, 0.75f);
    seen("1f");
    attrib4fv(tint, FLOATS);
    seen("4fv");
    attrib2d(tint, 0.125, 0.875);
    seen("2d");
    attrib3sv(tint, SHORTS);
    seen("3sv");
    attrib4sv(tint, SHORTS);
    seen("4sv");
    attrib4bv(tint, BYTES);
    seen("4bv");
    attrib4ubv(tint, UNSIGNED);
    seen("4ubv");
    attrib4nub(tint, 10, 100, 200, 255);
    seen("4Nub");
    attrib4nubv(tint, SCALED);
    seen("4Nubv");
    attrib4nbv(tint, BYTES);
    seen("4Nbv");
    attrib4nsv(tint, WIDE);
    seen("4Nsv");
    attrib4niv(tint, LONG);
    seen("4Niv");
}

static void corners(DWORD tint, DWORD place) {
    static const float XY[4][2] = {{-0.5f, -0.5f}, {0.5f, -0.5f}, {0.5f, 0.5f}, {-0.5f, 0.5f}};
    int i;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    for (i = 0; i < 4; i++) {
        attrib3f(tint, i == 0 || i == 3 ? 1.0f : 0.0f, i == 1 || i == 2 ? 1.0f : 0.0f, 0.0f);
        attrib2f(place, XY[i][0], XY[i][1]);
    }
    glEnd();
    value("given by attribute", 0);
    pixel("left", 20, 32);
    pixel("right", 44, 32);
    pixel("outside", 8, 8);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD program;
    int i;
    int held = 0;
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
        glGetIntegerv(0x8869, &held);
        value("most attributes", held);
        program = create_program();
        value("unlinked", location_of(program, "tint"));
        program = built(TINTED, HELD);
        use_program(program);
        named(program);
        typed(location_of(program, "tint"));
        attrib2f(location_of(program, "shift"), 0.5f, 0.5f);
        seen("shifted");
        bind(program, 16, "tint");
        value("bind past the end", 0);
        bind(program, 3, "gl_Color");
        value("bind builtin", 0);
        bind(program, 5, "tint");
        bind(program, 9, "shift");
        bind(program, 2, "nothing");
        value("bound before linking", location_of(program, "tint") == 5);
        link_program(program);
        value("tint bound", location_of(program, "tint"));
        value("shift bound", location_of(program, "shift"));
        use_program(program);
        attrib4f(5, 0.0f, 1.0f, 1.0f, 1.0f);
        attrib2f(9, 0.0f, 0.0f);
        seen("after linking");
        attrib4f(16, 1.0f, 1.0f, 1.0f, 1.0f);
        value("value past the end", 0);
        program = built(PLACED, HELD);
        use_program(program);
        value("first place", location_of(program, "place"));
        corners(location_of(program, "tint"), location_of(program, "place"));
        bind(program, 0, "place");
        bind(program, 1, "tint");
        link_program(program);
        use_program(program);
        value("place bound", location_of(program, "place"));
        corners(1, 0);
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2attrib: exit\r\n");
    ExitProcess(42);
}
