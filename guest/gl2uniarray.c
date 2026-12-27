/*
 * 配列の一様変数の要素の場所と、続けて置く値。場所の番号は実装が決めるので、-1 かと同じかだけを書き出す。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const SHIFTED = "uniform vec2 shift[2];\nvoid main() { gl_Position = vec4(gl_Vertex.xy + shift[1] - shift[0], 0.0, 1.0); }\n";
static const char *const TINTED = "uniform float level[4];\nuniform vec3 tint[2];\nuniform mat2 m[2];\nuniform float pick;\nuniform float single;\n"
    "void main() { int i = int(pick); vec2 p = m[1] * vec2(1.0, 0.0) + m[0] * vec2(0.0, single); gl_FragColor = vec4(level[0] + level[i], level[3] + tint[i].g, tint[1].b + p.x + p.y, 1.0); }\n";

/* 名前、戻り値、引数。 */
#define UNIFORMS(f)                                                                                                        \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))                                         \
    f(uniform1f, "glUniform1f", void, (int location, float x))                                                             \
    f(uniform1fv, "glUniform1fv", void, (int location, int count, const float *values))                                    \
    f(uniform2fv, "glUniform2fv", void, (int location, int count, const float *values))                                    \
    f(uniform3fv, "glUniform3fv", void, (int location, int count, const float *values))                                    \
    f(uniform_matrix, "glUniformMatrix2fv", void, (int location, int count, BYTE transpose, const float *values))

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

static const float STEPS[8] = {0.2f, 0.4f, 0.0f, 0.2f, 0.2f, 0.2f, 0.2f, 0.2f};
static const float COLORS[9] = {0.0f, 0.2f, 0.0f, 0.0f, 0.4f, 0.2f, 1.0f, 1.0f, 1.0f};
static const float MATRICES[12] = {0.2f, 0.0f, 0.0f, 0.2f, 0.4f, 0.2f, 0.0f, 0.0f, 1.0f, 1.0f, 1.0f, 1.0f};
static const float SHIFTS[4] = {0.0f, 0.0f, 0.5f, 0.0f};

static void seen(void) {
    square();
    value("drawn", 0);
    pixel("center", 32, 32);
    pixel("moved", 47, 32);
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
        program = built(SHIFTED, TINTED);
        level = location_of(program, "level");
        value("level", level != -1);
        value("first is the array", location_of(program, "level[0]") == level);
        value("second", location_of(program, "level[1]") != -1);
        value("second apart", location_of(program, "level[1]") != level);
        value("past", (DWORD)location_of(program, "level[4]"));
        value("leading zero", (DWORD)(location_of(program, "level[01]") == -1));
        value("negative", (DWORD)location_of(program, "level[-1]"));
        value("open", (DWORD)location_of(program, "level["));
        value("empty is the first", location_of(program, "level[]") == level);
        value("element of one", location_of(program, "single[0]") == location_of(program, "single"));
        value("second of one", (DWORD)location_of(program, "single[1]"));
        value("element of matrix", location_of(program, "m[1]") != -1);
        use_program(program);
        uniform2fv(location_of(program, "shift"), 2, SHIFTS);
        value("shifts", 0);
        uniform1fv(level, 4, STEPS);
        value("four", 0);
        uniform3fv(location_of(program, "tint"), 2, COLORS);
        value("colors", 0);
        uniform_matrix(location_of(program, "m"), 2, 0, MATRICES);
        value("matrices", 0);
        uniform1f(location_of(program, "single"), 1.0f);
        uniform1f(location_of(program, "pick"), 1.0f);
        value("single", 0);
        seen();
        uniform1f(location_of(program, "level[1]"), 0.6f);
        value("one element", 0);
        seen();
        uniform1fv(location_of(program, "level[3]"), 4, STEPS + 1);
        value("past the end", 0);
        uniform3fv(location_of(program, "tint[1]"), 3, COLORS);
        value("colors past the end", 0);
        uniform_matrix(location_of(program, "m[1]"), 2, 1, MATRICES);
        value("matrices past the end", 0);
        seen();
        uniform2fv(level, 1, STEPS);
        value("two into one", 0);
        uniform1fv(location_of(program, "single"), 2, STEPS);
        value("two into a single", 0);
        uniform1fv(level, -1, STEPS);
        value("negative count", 0);
        uniform1fv(level, 0, STEPS);
        value("no values", 0);
        seen();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2uniarray: exit\r\n");
    ExitProcess(42);
}
