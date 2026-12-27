/*
 * 一様変数の場所と値の設定。誤りになる呼び方と、設定した値が描く色と位置に出ること、値がプログラムごとに残ることを確かめる。
 * 場所の番号は実装が決めるので、-1 かどうかだけを書き出す。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const TURNED = "uniform mat4 turn;\nvoid main() { gl_Position = turn * gl_Vertex; }\n";
static const char *const TINTED = "uniform vec4 shade;\nuniform float level;\nvoid main() { gl_FragColor = vec4(shade.r * level, shade.g, shade.b, 1.0); }\n";

/* 名前、戻り値、引数。 */
#define UNIFORMS(f)                                                                                                        \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))                                         \
    f(uniform1f, "glUniform1f", void, (int location, float x))                                                             \
    f(uniform4f, "glUniform4f", void, (int location, float x, float y, float z, float w))                                  \
    f(uniform4fv, "glUniform4fv", void, (int location, int count, const float *values))                                    \
    f(uniform1i, "glUniform1i", void, (int location, int x))                                                               \
    f(uniform_matrix, "glUniformMatrix4fv", void, (int location, int count, BYTE transpose, const float *values))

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

static const float STILL[16] = {1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f};
/* 行の順の、右へ 0.5 の平行移動。 */
static const float ACROSS[16] = {1.0f, 0.0f, 0.0f, 0.5f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f};
static const float BLUE[8] = {0.0f, 0.0f, 1.0f, 1.0f, 0.0f, 0.0f, 1.0f, 1.0f};

static void seen(void) {
    square();
    value("drawn", 0);
    pixel("center", 32, 32);
    pixel("inside", 17, 17);
    pixel("moved", 47, 32);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD program;
    int turn;
    int shade;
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
        program = create_program();
        value("unlinked", (DWORD)location_of(program, "shade"));
        value("unknown program", (DWORD)location_of(program + 40, "shade"));
        delete_program(program);
        program = built(TURNED, TINTED);
        turn = location_of(program, "turn");
        shade = location_of(program, "shade");
        level = location_of(program, "level");
        value("turn", turn != -1);
        value("shade", shade != -1);
        value("level", level != -1);
        value("apart", turn != shade && shade != level && turn != level);
        value("missing", (DWORD)location_of(program, "nothing"));
        value("built in", (DWORD)location_of(program, "gl_ModelViewProjectionMatrix"));
        uniform4f(shade, 1.0f, 1.0f, 0.0f, 1.0f);
        value("without program", 0);
        uniform4f(-1, 1.0f, 1.0f, 0.0f, 1.0f);
        value("without program at -1", 0);
        use_program(program);
        seen();
        uniform_matrix(turn, 1, 0, STILL);
        value("matrix", 0);
        uniform4f(shade, 1.0f, 1.0f, 0.0f, 1.0f);
        value("vector", 0);
        uniform1f(level, 1.0f);
        value("scalar", 0);
        seen();
        uniform4f(-1, 0.0f, 0.0f, 0.0f, 0.0f);
        value("at -1", 0);
        uniform4f(level, 0.0f, 0.0f, 0.0f, 0.0f);
        value("four into one", 0);
        uniform1f(shade, 0.0f);
        value("one into four", 0);
        uniform1i(level, 0);
        value("integer into float", 0);
        uniform1f(1000, 0.0f);
        value("far location", 0);
        uniform4fv(shade, -1, BLUE);
        value("negative count", 0);
        uniform4fv(shade, 2, BLUE);
        value("two into one vector", 0);
        uniform4fv(shade, 0, BLUE);
        value("no vectors", 0);
        seen();
        uniform1f(level, 0.0f);
        uniform_matrix(turn, 1, 1, ACROSS);
        value("transposed", 0);
        seen();
        use_program(0);
        use_program(program);
        seen();
        uniform4fv(shade, 1, BLUE);
        uniform_matrix(turn, 1, 0, STILL);
        seen();
        link_program(program);
        program_is("relinked", program, LINK_STATUS);
        seen();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2uniform: exit\r\n");
    ExitProcess(42);
}
