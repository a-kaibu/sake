/*
 * 整数と真偽のベクトルの一様変数と、ベクトルの比較の組み込み関数。型に合わない呼び方の誤りと、有効な一様変数の型も書き出す。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const PLACED = "void main() { gl_Position = gl_Vertex; }\n";
static const char *const SHADED = "#version 120\nuniform ivec2 pair; uniform ivec3 list[2]; uniform ivec4 quad; uniform bvec2 flags; uniform bvec3 marks; uniform bvec4 four; uniform vec3 near;\n"
    "void main() { ivec3 sum = list[0] + list[1] * 2; bvec3 less = lessThan(near, vec3(sum)); bvec3 same = equal(marks, not(bvec3(flags, four.w))); "
    "bvec4 above = greaterThanEqual(quad, ivec4(pair, pair.yx)); vec2 mixed = vec2(pair) * 0.1 + quad.xy * vec2(0.05); "
    "float low = mixed.x + (any(less) ? 0.25 : 0.0) + (all(less) ? 0.125 : 0.0); "
    "float high = mixed.y + (any(same) ? 0.25 : 0.0) + (notEqual(sum, ivec3(5)) == bvec3(true) ? 0.125 : 0.0); "
    "float third = float(above.x) * 0.5 + float(above.w) * 0.25 + float(four.z) * 0.125 + float(lessThanEqual(sum.xy, quad.zw).y) * 0.0625; "
    "gl_FragColor = vec4(low, high, third, float(greaterThan(near.zyx, near).x)); }\n";

/* 名前、戻り値、引数。 */
#define UNIFORMS(f)                                                                                    \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))                     \
    f(uniform2f, "glUniform2f", void, (int location, float x, float y))                                \
    f(uniform3f, "glUniform3f", void, (int location, float x, float y, float z))                       \
    f(uniform1i, "glUniform1i", void, (int location, int x))                                           \
    f(uniform2i, "glUniform2i", void, (int location, int x, int y))                                    \
    f(uniform3i, "glUniform3i", void, (int location, int x, int y, int z))                             \
    f(uniform4i, "glUniform4i", void, (int location, int x, int y, int z, int w))                      \
    f(uniform1iv, "glUniform1iv", void, (int location, int count, const int *values))                  \
    f(uniform2iv, "glUniform2iv", void, (int location, int count, const int *values))                  \
    f(uniform3iv, "glUniform3iv", void, (int location, int count, const int *values))                  \
    f(uniform4iv, "glUniform4iv", void, (int location, int count, const int *values))                  \
    f(uniform4fv, "glUniform4fv", void, (int location, int count, const float *values))                \
    f(active_uniform, "glGetActiveUniform", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name)) \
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

static const int LISTED[6] = {1, 2, 3, 4, -1, 0};
static const int FOURS[4] = {4, 0, 9, -3};
static const float REALS[4] = {0.0f, -2.5f, 0.25f, 0.0f};

static DWORD program;

static void held(const char *name, int count) {
    int place = location_of(program, name);
    static int integers[4];
    static float floats[4];
    int i;
    for (i = 0; i < 4; i++) {
        integers[i] = 0x7777;
        floats[i] = 77.0f;
    }
    get_integers(program, place, integers);
    get_floats(program, place, floats);
    for (i = 0; i < count; i++) {
        value(name, (DWORD)integers[i]);
        value(name, *(DWORD *)&floats[i]);
    }
}

static void seen(void) {
    held("pair", 3);
    held("list[0]", 3);
    held("list[1]", 3);
    held("quad", 4);
    held("flags", 2);
    held("marks", 3);
    held("four", 4);
    square();
    value("drawn", 0);
    pixel("center", 32, 32);
}

static void listed(void) {
    static char name[64];
    static int length;
    static int size;
    static DWORD type;
    DWORD i;
    program_is("active uniforms", program, 0x8B86);
    for (i = 0; i < 7; i++) {
        active_uniform(program, i, 64, &length, &size, &type, name);
        line(name, type);
        value("size", (DWORD)size);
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
        uniform3f(location_of(program, "near"), 0.5f, 6.0f, 100.0f);
        seen();
        uniform2i(location_of(program, "pair"), 2, 3);
        value("two integers", 0);
        uniform3iv(location_of(program, "list"), 2, LISTED);
        value("integer triples", 0);
        uniform4i(location_of(program, "quad"), 2, 1, 3, 8);
        value("four integers", 0);
        uniform2i(location_of(program, "flags"), 0, 7);
        value("integers to bvec2", 0);
        uniform3f(location_of(program, "marks"), 0.0f, 0.5f, -0.0f);
        value("floats to bvec3", 0);
        uniform4fv(location_of(program, "four"), 1, REALS);
        value("floats to bvec4", 0);
        seen();
        uniform2f(location_of(program, "pair"), 1.0f, 1.0f);
        value("floats to ivec2", 0);
        uniform1i(location_of(program, "pair"), 1);
        value("one to ivec2", 0);
        uniform3i(location_of(program, "quad"), 1, 1, 1);
        value("three to ivec4", 0);
        uniform1iv(location_of(program, "flags"), 2, LISTED);
        value("one to bvec2", 0);
        uniform2iv(location_of(program, "flags"), 1, FOURS);
        value("pair to bvec2", 0);
        uniform3i(location_of(program, "marks"), 1, 0, 1);
        value("integers to bvec3", 0);
        uniform4iv(location_of(program, "four"), 1, FOURS);
        value("integers to bvec4", 0);
        uniform2iv(location_of(program, "pair"), 2, LISTED);
        value("two pairs to one", 0);
        uniform2i(-1, 1, 1);
        value("nowhere", 0);
        seen();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2ivec: exit\r\n");
    ExitProcess(42);
}
