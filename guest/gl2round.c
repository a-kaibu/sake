/*
 * OpenGL 2.x の固定機能の色と線形フィルターの丸め。gl2buffer と同じく、Windows の互換パックで測る。
 * 8 ビットの面の真ん中の値、頂点の間の色、テクスチャと色の積、glClear の色を書き出す。
 */
#include "glbits.h"
#include "wgl.h"

static void value(const char *name, DWORD got) {
    line(name, got);
}

static void pixel(const char *name, int x, int y) {
    static DWORD seen;
    glReadPixels(x, y, 1, 1, 0x1908, 0x1401, &seen);
    value(name, seen & 0x00FFFFFFu);
}

static void square(float s0, float s1, float t) {
    glBegin(7);
    glTexCoord2f(s0, t);
    glVertex2f(-0.5f, -0.5f);
    glTexCoord2f(s1, t);
    glVertex2f(0.5f, -0.5f);
    glTexCoord2f(s1, t);
    glVertex2f(0.5f, 0.5f);
    glTexCoord2f(s0, t);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
}

/* 一色の四角。値は三つずつ、赤・緑・青に置く。 */
static void flat(void) {
    static const float values[] = {0.1f, 0.3f, 0.5f, 0.7f, 0.9f, 0.002f, 0.4999f, 0.5001f, 0.25f, 0.75f, 0.999f, 0.998f};
    int i;
    for (i = 0; i < (int)(sizeof values / sizeof *values); i += 3) {
        glClear(GL_COLOR_BUFFER_BIT);
        glColor3f(values[i], values[i + 1], values[i + 2]);
        square(0.0f, 0.0f, 0.0f);
        pixel("flat", 32, 32);
    }
}

static void gradient(void) {
    int x;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glColor3f(0.0f, 0.1f, 1.0f);
    glVertex2f(-0.5f, -0.5f);
    glColor3f(1.0f, 0.4f, 0.2f);
    glVertex2f(0.5f, -0.5f);
    glVertex2f(0.5f, 0.5f);
    glColor3f(0.0f, 0.1f, 1.0f);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
    for (x = 16; x < 48; x += 3) {
        pixel("gradient", x, 32);
    }
}

static void image(DWORD filter, int width, int height, const void *texels, int level) {
    glTexParameteri(0x0DE1, 0x2801, (int)filter);
    glTexParameteri(0x0DE1, 0x2800, 0x2601);
    glTexImage2D(0x0DE1, level, 0x1908, width, height, 0, 0x1908, 0x1401, texels);
}

static void modulated(void) {
    static const DWORD texel = 0xFF7F33C9u;
    static const float colors[] = {0.1f, 0.3f, 0.5f, 0.7f, 0.9f, 0.6f, 1.0f, 0.25f, 0.75f};
    int i;
    image(0x2600, 1, 1, &texel, 0);
    glEnable(0x0DE1);
    for (i = 0; i < (int)(sizeof colors / sizeof *colors); i += 3) {
        glClear(GL_COLOR_BUFFER_BIT);
        glColor3f(colors[i], colors[i + 1], colors[i + 2]);
        square(0.5f, 0.5f, 0.5f);
        pixel("modulate", 32, 32);
    }
    glColor3f(1.0f, 1.0f, 1.0f);
}

static void cleared(void) {
    static const float values[] = {0.1f, 0.3f, 0.5f, 0.7f, 0.9f, 0.002f};
    int i;
    for (i = 0; i < (int)(sizeof values / sizeof *values); i += 3) {
        glClearColor(values[i], values[i + 1], values[i + 2], 1.0f);
        glClear(GL_COLOR_BUFFER_BIT);
        pixel("clear", 32, 32);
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
    glViewport(0, 0, 64, 64);
    flat();
    gradient();
    modulated();
    glDisable(0x0DE1);
    cleared();
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    put("gl2round: exit\r\n");
    ExitProcess(42);
}
