/*
 * texture2DProj の、座標を最後の成分で割って引く画素を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const PLACED = "varying vec4 at;\nvoid main() { at = vec4(gl_Vertex.xy * 1.5 + 0.5, 0.0, 1.0); at *= 1.0 + gl_Vertex.x * 0.75 + gl_Vertex.y * 0.25; gl_Position = vec4(gl_Vertex.xy, 0.0, 1.0); }\n";
static const char *const FOUR = "varying vec4 at;\nuniform sampler2D first;\nvoid main() { gl_FragColor = texture2DProj(first, at); }\n";
static const char *const THREE = "varying vec4 at;\nuniform sampler2D first;\nvoid main() { gl_FragColor = texture2DProj(first, at.xyw); }\n";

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

static void seen(void) {
    int i;
    square();
    value("drawn", 0);
    for (i = 17; i < 48; i += 5) {
        pixel("row", i, 24);
        pixel("column", 40, i);
        pixel("slant", i, i);
    }
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD program;
    DWORD names[1];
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
        glGenTextures(1, names);
        glBindTexture(0x0DE1, names[0]);
        glTexImage2D(0x0DE1, 0, 4, 2, 2, 0, 0x1908, 0x1401, QUARTERS);
        glTexParameteri(0x0DE1, 0x2801, 0x2600);
        glTexParameteri(0x0DE1, 0x2800, 0x2600);
        program = built(PLACED, FOUR);
        use_program(program);
        value("four", 0);
        seen();
        program = built(PLACED, THREE);
        use_program(program);
        value("three", 0);
        seen();
        glTexParameteri(0x0DE1, 0x2801, 0x2601);
        glTexParameteri(0x0DE1, 0x2800, 0x2601);
        value("linear", 0);
        seen();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2proj: exit\r\n");
    ExitProcess(42);
}
