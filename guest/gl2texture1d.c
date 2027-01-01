/*
 * sampler1D と texture1D・texture1DProj。1 次元のテクスチャの選び方と、同じ単位の 2 次元との取り違えを確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const PLACED = "varying vec2 at;\nvoid main() { at = gl_Vertex.xy * 1.5 + 0.5; gl_Position = vec4(gl_Vertex.xy, 0.0, 1.0); }\n";
static const char *const PLAIN = "varying vec2 at;\nuniform sampler1D line_of;\nvoid main() { gl_FragColor = texture1D(line_of, at.x); }\n";
static const char *const HALVED = "varying vec2 at;\nuniform sampler1D line_of;\nvoid main() { gl_FragColor = texture1DProj(line_of, vec2(at.x, 2.0)); }\n";
static const char *const FOURTH = "varying vec2 at;\nuniform sampler1D line_of;\nvoid main() { gl_FragColor = texture1DProj(line_of, vec4(at.x, 7.0, 9.0, 0.5)); }\n";
static const char *const BOTH = "varying vec2 at;\nuniform sampler1D line_of;\nuniform sampler2D plane_of;\n"
    "void main() { gl_FragColor = texture1D(line_of, at.x) * 0.5 + texture2D(plane_of, at) * 0.5; }\n";

/* 名前、戻り値、引数。 */
#define UNIFORMS(f)                                                                  \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))   \
    f(uniform1f, "glUniform1f", void, (int location, float x))                       \
    f(uniform1i, "glUniform1i", void, (int location, int x))                         \
    f(active, "glActiveTexture", void, (DWORD unit))                                   \
    f(active_uniform, "glGetActiveUniform", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name))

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

static const DWORD STRIP[4] = {0xFF0000C8u, 0xFF00C800u, 0xFFC80000u, 0xFF28C8F0u};
static const DWORD QUARTERS[4] = {0xFF808080u, 0xFF404040u, 0xFF202020u, 0xFFF0F0F0u};

static void seen(void) {
    square();
    value("drawn", glGetError());
    pixel("lower left", 24, 24);
    pixel("lower right", 40, 24);
    pixel("upper left", 24, 40);
    pixel("upper right", 40, 40);
    pixel("middle", 32, 32);
    pixel("corner", 17, 17);
}

static void filtered(int filter, int wrap) {
    glTexParameteri(0x0DE0, 0x2801, filter);
    glTexParameteri(0x0DE0, 0x2800, filter);
    glTexParameteri(0x0DE0, 0x2802, wrap);
}

static void typed(DWORD program) {
    static char name[64];
    static int length;
    static int size;
    static DWORD type;
    DWORD i;
    for (i = 0; i < 2; i++) {
        type = 0;
        name[0] = 0;
        active_uniform(program, i, sizeof name, &length, &size, &type, name);
        put(name);
        put("\r\n");
        value("type", type);
        value("error", glGetError());
    }
}

static void tried(const char *name, const char *fragment) {
    DWORD program;
    put(name);
    put("\r\n");
    program = built(PLACED, fragment);
    use_program(program);
    seen();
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
        glGenTextures(2, names);
        glBindTexture(0x0DE0, names[0]);
        glTexImage1D(0x0DE0, 0, 4, 4, 0, 0x1908, 0x1401, STRIP);
        tried("unfinished chain", PLAIN);
        filtered(0x2600, 0x2901);
        tried("nearest repeat", PLAIN);
        filtered(0x2601, 0x2901);
        tried("linear repeat", PLAIN);
        filtered(0x2600, 0x2900);
        tried("nearest clamp", PLAIN);
        tried("halved", HALVED);
        tried("fourth", FOURTH);
        glBindTexture(0x0DE1, names[1]);
        glTexImage2D(0x0DE1, 0, 4, 2, 2, 0, 0x1908, 0x1401, QUARTERS);
        glTexParameteri(0x0DE1, 0x2801, 0x2600);
        glTexParameteri(0x0DE1, 0x2800, 0x2600);
        tried("both on unit zero", BOTH);
        program = built(PLACED, BOTH);
        use_program(program);
        typed(program);
        active(0x84C1);
        glBindTexture(0x0DE0, names[0]);
        uniform1i(location_of(program, "line_of"), 1);
        value("line on unit one", glGetError());
        seen();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2texture1d: exit\r\n");
    ExitProcess(42);
}
