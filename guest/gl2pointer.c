/*
 * 汎用の頂点属性の配列。glVertexAttribPointer の引数の誤り、型と正規化ごとの値の読み方、番号 0 の配列と頂点の配列の
 * どちらが位置になるか、要素の番号の並び、バッファ、表示リスト、状態の積み場を画素で確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const PLACED = "attribute vec2 place;\nattribute vec4 tint;\nvarying vec4 held;\nvoid main() { held = tint; gl_Position = vec4(place, 0.0, 1.0); }\n";
/* 0 の近くの値を大きくして、正規化の式の違いを見分ける。 */
static const char *const SPREAD = "attribute vec2 place;\nattribute vec4 tint;\nvarying vec4 held;\nvoid main() { held = vec4(tint.xyz * 100.0, 1.0); gl_Position = vec4(place, 0.0, 1.0); }\n";
static const char *const HELD = "varying vec4 held;\nvoid main() { gl_FragColor = held; }\n";

/* 名前、戻り値、引数。 */
#define ARRAYS(f)                                                                                                        \
    f(bind, "glBindAttribLocation", void, (DWORD program, DWORD index, const char *name))                                \
    f(pointer_to, "glVertexAttribPointer", void, (DWORD index, int size, DWORD type, BYTE normalized, int stride, const void *at)) \
    f(enable_array, "glEnableVertexAttribArray", void, (DWORD index))                                                    \
    f(disable_array, "glDisableVertexAttribArray", void, (DWORD index))                                                  \
    f(attrib4f, "glVertexAttrib4f", void, (DWORD index, float x, float y, float z, float w))                             \
    f(gen_buffers, "glGenBuffers", void, (int count, DWORD *names))                                                      \
    f(bind_buffer, "glBindBuffer", void, (DWORD target, DWORD name))                                                     \
    f(buffer_data, "glBufferData", void, (DWORD target, int size, const void *data, DWORD usage))

ARRAYS(DECLARE)
#define FIND_ONE(pointer, name, result, arguments)                    \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name);    \
    line(name, pointer != NULL);                                      \
    all = all && pointer != NULL;

static int found(void) {
    int all = 1;
    ARRAYS(FIND_ONE)
    return all;
}

static DWORD built(const char *vertex) {
    DWORD program = create_program();
    DWORD first = create_shader(VERTEX_SHADER);
    DWORD second = create_shader(FRAGMENT_SHADER);
    const char *fragment = HELD;
    source_of(first, 1, &vertex, 0);
    source_of(second, 1, &fragment, 0);
    compile_shader(first);
    compile_shader(second);
    attach_shader(program, first);
    attach_shader(program, second);
    bind(program, 0, "place");
    bind(program, 1, "tint");
    link_program(program);
    program_is("link status", program, LINK_STATUS);
    return program;
}

static void pixel(const char *name, int x, int y) {
    static DWORD seen;
    glReadPixels(x, y, 1, 1, 0x1908, 0x1401, &seen);
    value(name, seen & 0x00FFFFFFu);
}

static const float XY[8] = {-0.5f, -0.5f, 0.5f, -0.5f, 0.5f, 0.5f, -0.5f, 0.5f};
static const float SHIFTED[8] = {0.0f, 0.0f, 1.0f, 0.0f, 1.0f, 1.0f, 0.0f, 1.0f};
static const float COLORS[16] = {1, 0, 0, 1, 1, 0, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1};

static void look(const char *name) {
    value(name, 0);
    pixel("low", 24, 24);
    pixel("middle", 32, 32);
    pixel("right", 44, 40);
    pixel("high", 56, 56);
    glClear(GL_COLOR_BUFFER_BIT);
}

static void drawn(const char *name) {
    glDrawArrays(7, 0, 4);
    look(name);
}

static void errors(void) {
    pointer_to(16, 2, 0x1406, 0, 0, XY);
    value("index past", 0);
    pointer_to(1, 0, 0x1406, 0, 0, XY);
    value("size 0", 0);
    pointer_to(1, 5, 0x1406, 0, 0, XY);
    value("size 5", 0);
    pointer_to(1, 4, 0x1234, 0, 0, XY);
    value("type", 0);
    pointer_to(1, 4, 0x1406, 0, -1, XY);
    value("stride", 0);
    pointer_to(16, 4, 0x1234, 0, 0, XY);
    value("index and type", 0);
    pointer_to(1, 5, 0x1234, 0, -1, XY);
    value("size and type", 0);
    pointer_to(1, 4, 0x1407, 0, 0, XY);
    value("two bytes", 0);
    enable_array(16);
    value("enable past", 0);
    disable_array(16);
    value("disable past", 0);
    glBegin(7);
    pointer_to(1, 4, 0x1406, 0, 0, COLORS);
    enable_array(1);
    glEnd();
    value("between", 0);
}

/* 型 `type` の 4 成分の並び `data` を色にして描く。 */
static void typed(const char *name, DWORD type, const void *data) {
    pointer_to(1, 4, type, 1, 0, data);
    value(name, 0);
    drawn("normalized");
    pointer_to(1, 4, type, 0, 0, data);
    drawn("plain");
}

static void types(void) {
    static const signed char BYTES[16] = {0, 64, 127, 127, 0, 64, 127, 127, -1, -64, -128, 127, -1, -64, -128, 127};
    static const BYTE UNSIGNED[16] = {0, 1, 255, 255, 0, 1, 255, 255, 2, 128, 3, 255, 2, 128, 3, 255};
    static const short SHORTS[16] = {0, 163, 327, 32767, 0, 163, 327, 32767, -1, -163, -32768, 32767, -1, -163, -32768, 32767};
    static const unsigned short WIDE[16] = {0, 327, 655, 65535, 0, 327, 655, 65535, 1, 100, 65535, 65535, 1, 100, 65535, 65535};
    static const int LONGS[16] = {0, 10737418, 21474836, 2147483647, 0, 10737418, 21474836, 2147483647, -1, -10737418, -2147483647, 2147483647, -1, -10737418, -2147483647, 2147483647};
    static const unsigned int ULONGS[16] = {0, 21474836, 42949672, 4294967295u, 0, 21474836, 42949672, 4294967295u, 1, 100, 4294967295u, 4294967295u, 1, 100, 4294967295u, 4294967295u};
    static const double DOUBLES[16] = {0.001, 0.005, 0.009, 1, 0.001, 0.005, 0.009, 1, 0.002, 0.004, 0.006, 1, 0.002, 0.004, 0.006, 1};
    typed("byte", 0x1400, BYTES);
    typed("unsigned byte", 0x1401, UNSIGNED);
    typed("short", 0x1402, SHORTS);
    typed("unsigned short", 0x1403, WIDE);
    typed("int", 0x1404, LONGS);
    typed("unsigned int", 0x1405, ULONGS);
    typed("double", 0x140A, DOUBLES);
}

static void places(void) {
    static const unsigned short PICKS[4] = {0, 1, 2, 3};
    static const float PAIRS[16] = {-0.5f, -0.5f, 9, 9, 0.5f, -0.5f, 9, 9, 0.5f, 0.5f, 9, 9, -0.5f, 0.5f, 9, 9};
    DWORD name = 0;
    DWORD list;
    glClear(GL_COLOR_BUFFER_BIT);
    pointer_to(0, 2, 0x1406, 0, 0, XY);
    enable_array(0);
    pointer_to(1, 4, 0x1406, 0, 0, COLORS);
    enable_array(1);
    drawn("arrays");
    glDrawElements(7, 4, 0x1403, PICKS);
    look("elements");
    pointer_to(0, 2, 0x1406, 0, 16, PAIRS);
    drawn("stride");
    pointer_to(0, 2, 0x1406, 0, 0, XY);
    glVertexPointer(2, 0x1406, 0, SHIFTED);
    glEnableClientState(0x8074);
    drawn("both placed");
    disable_array(0);
    attrib4f(0, 0.25f, 0.25f, 0.0f, 1.0f);
    drawn("vertex array only");
    glDisableClientState(0x8074);
    drawn("no position");
    enable_array(0);
    disable_array(1);
    attrib4f(1, 0.0f, 0.0f, 1.0f, 1.0f);
    drawn("current color");
    pointer_to(1, 3, 0x1406, 0, 16, COLORS);
    enable_array(1);
    drawn("three components");
    pointer_to(1, 4, 0x1406, 0, 0, COLORS);
    glPushClientAttrib(2);
    disable_array(1);
    pointer_to(0, 2, 0x1406, 0, 0, SHIFTED);
    glPopClientAttrib();
    drawn("popped");
    list = 1;
    glNewList(list, 0x1300);
    glDrawArrays(7, 0, 4);
    glEndList();
    disable_array(1);
    glCallList(list);
    look("listed");
    enable_array(1);
    gen_buffers(1, &name);
    bind_buffer(0x8892, name);
    buffer_data(0x8892, sizeof COLORS, COLORS, 0x88E4);
    pointer_to(1, 4, 0x1406, 0, 0, NULL);
    bind_buffer(0x8892, 0);
    drawn("buffer");
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD program;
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
        program = built(PLACED);
        use_program(program);
        errors();
        disable_array(1);
        places();
        program = built(SPREAD);
        use_program(program);
        types();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2pointer: exit\r\n");
    ExitProcess(42);
}
