/*
 * プログラムを選んで描く。頂点の段の位置と、頂点の色を渡す varying と、画素の段の色。Windows の互換パックで測る。色は 0 と 1 だけ
 * を使い、画素が仕様で決まる所だけを読む。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const PLACED = "void main() { gl_Position = ftransform(); }\n";
static const char *const GREEN = "void main() { gl_FragColor = vec4(0.0, 1.0, 0.0, 1.0); }\n";
static const char *const PASSING = "varying vec4 shade;\nvoid main() { shade = gl_Color; gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex; }\n";
static const char *const SHADED = "varying vec4 shade;\nvoid main() { gl_FragColor = shade.bgra; }\n";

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

static void seen(void) {
    value("drawn", 0);
    pixel("center", 32, 32);
    pixel("inside", 17, 17);
    pixel("outside", 14, 14);
    pixel("corner", 1, 1);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD green;
    DWORD shaded;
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
    if (find()) {
        glViewport(0, 0, 64, 64);
        green = built(PLACED, GREEN);
        shaded = built(PASSING, SHADED);
        use_program(green);
        glColor3f(1.0f, 0.0f, 0.0f);
        square();
        seen();
        glMatrixMode(0x1700);
        glTranslatef(0.5f, 0.0f, 0.0f);
        square();
        seen();
        pixel("moved", 47, 32);
        glLoadIdentity();
        use_program(shaded);
        square();
        seen();
        glColor3f(0.0f, 1.0f, 1.0f);
        square();
        seen();
        use_program(0);
        glColor3f(1.0f, 0.0f, 0.0f);
        square();
        seen();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2draw: exit\r\n");
    ExitProcess(42);
}
