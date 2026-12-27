/*
 * sampler2D と texture2D。単位の選び方、見つけ方と端の外、揃っていないテクスチャを確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const PLACED = "varying vec2 at;\nvoid main() { at = gl_Vertex.xy * 1.5 + 0.5; gl_Position = vec4(gl_Vertex.xy, 0.0, 1.0); }\n";
static const char *const SAMPLED = "varying vec2 at;\nuniform sampler2D first;\nvoid main() { gl_FragColor = texture2D(first, at); }\n";
static const char *const MIXED = "varying vec2 at;\nuniform sampler2D first;\nuniform sampler2D second;\nuniform float level;\n"
    "void main() { vec4 a = texture2D(first, at); vec4 b = texture2D(second, at * 0.5); gl_FragColor = vec4(a.rg, b.b, 1.0) * level + vec4(0.0, 0.0, 0.0, a.a); }\n";

/* 名前、戻り値、引数。 */
#define UNIFORMS(f)                                                                  \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))   \
    f(uniform1f, "glUniform1f", void, (int location, float x))                       \
    f(uniform1i, "glUniform1i", void, (int location, int x))                         \
    f(active, "glActiveTexture", void, (DWORD unit))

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

static const DWORD QUARTERS[4] = {0xFF0000C8u, 0xFF00C800u, 0xFFC80000u, 0xFF28C8F0u};
static const BYTE PLAIN[12] = {40, 80, 120, 200, 160, 120, 0, 40, 80, 240, 200, 160};

static void seen(void) {
    square();
    value("drawn", 0);
    pixel("lower left", 24, 24);
    pixel("lower right", 40, 24);
    pixel("upper left", 24, 40);
    pixel("upper right", 40, 40);
    pixel("middle", 32, 32);
    pixel("corner", 17, 17);
}

static void filtered(int filter, int wrap) {
    glTexParameteri(0x0DE1, 0x2801, filter);
    glTexParameteri(0x0DE1, 0x2800, filter);
    glTexParameteri(0x0DE1, 0x2802, wrap);
    glTexParameteri(0x0DE1, 0x2803, wrap);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD program;
    DWORD names[2];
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
        glPixelStorei(0x0CF5, 1);
        program = built(PLACED, SAMPLED);
        use_program(program);
        value("sampler place", location_of(program, "first") != -1);
        seen();
        glGenTextures(2, names);
        glBindTexture(0x0DE1, names[0]);
        glTexImage2D(0x0DE1, 0, 4, 2, 2, 0, 0x1908, 0x1401, QUARTERS);
        value("unfinished chain", 0);
        seen();
        filtered(0x2600, 0x2901);
        value("nearest repeat", 0);
        seen();
        filtered(0x2601, 0x2901);
        value("linear repeat", 0);
        seen();
        filtered(0x2600, 0x2900);
        value("nearest clamp", 0);
        seen();
        glTexImage2D(0x0DE1, 0, 3, 2, 2, 0, 0x1907, 0x1401, PLAIN);
        value("three components", 0);
        seen();
        uniform1f(location_of(program, "first"), 0.0f);
        value("float into sampler", 0);
        uniform1i(location_of(program, "first"), 1);
        value("unit one", 0);
        seen();
        active(0x84C1);
        glBindTexture(0x0DE1, names[1]);
        glTexImage2D(0x0DE1, 0, 4, 2, 2, 0, 0x1908, 0x1401, QUARTERS);
        filtered(0x2600, 0x2901);
        value("bound on unit one", 0);
        seen();
        program = built(PLACED, MIXED);
        use_program(program);
        uniform1i(location_of(program, "first"), 1);
        uniform1i(location_of(program, "second"), 0);
        uniform1f(location_of(program, "level"), 1.0f);
        value("two samplers", 0);
        seen();
        active(0x84C0);
        glBindTexture(0x0DE1, 0);
        value("unit zero unbound", 0);
        seen();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2texture: exit\r\n");
    ExitProcess(42);
}
