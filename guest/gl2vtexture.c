/*
 * 頂点の段でテクスチャを引く texture2DLod・texture2D と、画素の段の texture2DLod。段の選び方を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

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

#define VERTEX(call) "uniform sampler2D plane_of;\nvoid main() { gl_Position = vec4(gl_Vertex.xy, 0.0, 1.0); gl_FrontColor = " call "; }\n"
#define AT "gl_Vertex.xy + 0.5"
static const char *const COLOURED = "void main() { gl_FragColor = gl_Color; }\n";
static const char *const PLACED = "varying vec2 at;\nvoid main() { at = gl_Vertex.xy + 0.5; gl_Position = vec4(gl_Vertex.xy, 0.0, 1.0); }\n";
static const char *const NAKED = "varying vec2 at;\nuniform sampler2D plane_of;\nvoid main() { gl_FragColor = texture2DLod(plane_of, at, 1.0); }\n";
static const char *const ASKED = "#extension GL_ARB_shader_texture_lod : enable\nvarying vec2 at;\nuniform sampler2D plane_of;\nvoid main() { gl_FragColor = texture2DLod(plane_of, at, 1.0); }\n";

static DWORD texels[3][16];

static void square(void) {
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glVertex2f(-0.4375f, -0.4375f);
    glVertex2f(0.4375f, -0.4375f);
    glVertex2f(0.4375f, 0.4375f);
    glVertex2f(-0.4375f, 0.4375f);
    glEnd();
}

static void seen(void) {
    square();
    value("drawn", glGetError());
    pixel("lower left", 20, 20);
    pixel("lower right", 41, 20);
    pixel("upper left", 20, 41);
    pixel("upper right", 41, 41);
    pixel("middle", 32, 32);
}

static void tried(const char *name, const char *vertex, const char *fragment) {
    DWORD program;
    put(name);
    put("\r\n");
    program = built(vertex, fragment);
    use_program(program);
    seen();
}

static void filtered(int least, int most) {
    glTexParameteri(0x0DE1, 0x2801, least);
    glTexParameteri(0x0DE1, 0x2800, most);
}

static void asked(const char *name, DWORD word) {
    static int answer;
    answer = -1;
    glGetIntegerv(word, &answer);
    value(name, (DWORD)answer);
    value("error", glGetError());
}

static void levels(void) {
    tried("level zero", VERTEX("texture2DLod(plane_of, " AT ", 0.0)"), COLOURED);
    tried("level one", VERTEX("texture2DLod(plane_of, " AT ", 1.0)"), COLOURED);
    tried("level two", VERTEX("texture2DLod(plane_of, " AT ", 2.0)"), COLOURED);
    tried("below the half", VERTEX("texture2DLod(plane_of, " AT ", 0.4)"), COLOURED);
    tried("above the half", VERTEX("texture2DLod(plane_of, " AT ", 0.6)"), COLOURED);
    tried("past the last", VERTEX("texture2DLod(plane_of, " AT ", 7.0)"), COLOURED);
    tried("negative", VERTEX("texture2DLod(plane_of, " AT ", -1.0)"), COLOURED);
    tried("without a level", VERTEX("texture2D(plane_of, " AT ")"), COLOURED);
    tried("projected", VERTEX("texture2DProjLod(plane_of, vec3(" AT ", 2.0), 1.0)"), COLOURED);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD names[1];
    int i;
    int level;
    int side;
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
        asked("vertex units", 0x8B4C);
        asked("combined units", 0x8B4D);
        glGenTextures(1, names);
        glBindTexture(0x0DE1, names[0]);
        for (level = 0; level < 3; level++) {
            side = 4 >> level;
            for (i = 0; i < side * side; i++) {
                texels[level][i] = 0xFF000000u | ((DWORD)(level * 100 + 20) << 16) | ((DWORD)(i / side * 40 + 30) << 8) | (DWORD)(i % side * 60 + 10);
            }
            glTexImage2D(0x0DE1, level, 4, side, side, 0, 0x1908, 0x1401, texels[level]);
        }
        tried("no mipmaps asked, level one", VERTEX("texture2DLod(plane_of, " AT ", 1.0)"), COLOURED);
        filtered(0x2700, 0x2600);
        levels();
        filtered(0x2702, 0x2600);
        tried("between levels", VERTEX("texture2DLod(plane_of, " AT ", 0.5)"), COLOURED);
        filtered(0x2600, 0x2601);
        tried("linear when magnified", VERTEX("texture2DLod(plane_of, vec2(0.5, 0.5), 0.0)"), COLOURED);
        tried("nearest when minified", VERTEX("texture2DLod(plane_of, vec2(0.5, 0.5), 1.0)"), COLOURED);
        filtered(0x2700, 0x2600);
        tried("fragment without the extension", PLACED, NAKED);
        tried("fragment with the extension", PLACED, ASKED);
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2vtexture: exit\r\n");
    ExitProcess(42);
}
