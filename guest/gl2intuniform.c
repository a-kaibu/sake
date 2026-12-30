/*
 * 整数と真偽の一様変数に置ける呼び方と、置いた値。型に合わない呼び方の誤りも書き出す。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const PLACED = "void main() { gl_Position = gl_Vertex; }\n";
static const char *const SHADED = "uniform int count;\nuniform bool flag;\nuniform int list[3];\nuniform bool marks[2];\n"
    "void main() { float low = float(count) * 0.2; float high = flag ? 0.6 : 0.2; int at = 1; "
    "float third = float(list[at] + list[2]) * 0.1 + (marks[0] && !marks[1] ? 0.4 : 0.0); gl_FragColor = vec4(low, high, third, 1.0); }\n";

/* 名前、戻り値、引数。 */
#define UNIFORMS(f)                                                                                    \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))                     \
    f(uniform1f, "glUniform1f", void, (int location, float x))                                         \
    f(uniform2f, "glUniform2f", void, (int location, float x, float y))                                \
    f(uniform1i, "glUniform1i", void, (int location, int x))                                           \
    f(uniform1iv, "glUniform1iv", void, (int location, int count, const int *values))                  \
    f(uniform1fv, "glUniform1fv", void, (int location, int count, const float *values))                \
    f(get_floats, "glGetUniformfv", void, (DWORD program, int location, float *out))                   \
    f(get_integers, "glGetUniformiv", void, (DWORD program, int location, int *out))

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

static const int LIST[3] = {7, 2, 3};
static const float REALS[2] = {0.0f, -2.5f};

static DWORD program;

static void held(const char *name) {
    int place = location_of(program, name);
    static int integers[4];
    static float floats[4];
    integers[0] = 0x7777;
    floats[0] = 77.0f;
    get_integers(program, place, integers);
    value(name, (DWORD)integers[0]);
    get_floats(program, place, floats);
    value(name, *(DWORD *)floats);
}

static void seen(void) {
    held("count");
    held("flag");
    held("list[1]");
    held("list[2]");
    held("marks[0]");
    held("marks[1]");
    square();
    value("drawn", 0);
    pixel("center", 32, 32);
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
        seen();
        uniform1i(location_of(program, "count"), 3);
        value("integer to int", 0);
        uniform1i(location_of(program, "flag"), 5);
        value("integer to bool", 0);
        uniform1iv(location_of(program, "list"), 3, LIST);
        value("integers to list", 0);
        uniform1fv(location_of(program, "marks"), 2, REALS);
        value("floats to bools", 0);
        seen();
        uniform1f(location_of(program, "count"), 2.0f);
        value("float to int", 0);
        uniform1fv(location_of(program, "list"), 1, REALS);
        value("floats to ints", 0);
        uniform2f(location_of(program, "count"), 1.0f, 1.0f);
        value("two to int", 0);
        uniform2f(location_of(program, "flag"), 1.0f, 1.0f);
        value("two to bool", 0);
        uniform1f(location_of(program, "flag"), 0.0f);
        value("zero to bool", 0);
        uniform1f(location_of(program, "marks[1]"), 0.5f);
        value("half to bool", 0);
        uniform1i(location_of(program, "marks[0]"), 0);
        value("zero integer to bool", 0);
        seen();
        uniform1f(location_of(program, "flag"), -0.0f);
        value("negative zero to bool", 0);
        held("flag");
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2intuniform: exit\r\n");
    ExitProcess(42);
}
