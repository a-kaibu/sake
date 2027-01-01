/*
 * 頂点の色が違う線と四角の、画素ごとの色を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

#define SIDE 16

static void seen_pixels(void) {
    static DWORD seen[SIDE * SIDE];
    int i;
    glReadPixels(0, 0, SIDE, SIDE, GL_RGBA, GL_UNSIGNED_BYTE, seen);
    for (i = 0; i < SIDE * SIDE; i++) {
        seen[i] &= 0x00FFFFFFu;
    }
    dump("row", (const BYTE *)seen, SIDE * 4, SIDE);
}

/* 16 画素の窓の座標で置く。 */
static void corner(float x, float y) {
    glVertex2f(x / 8.0f - 1.0f, y / 8.0f - 1.0f);
}

static void joined(float x0, float y0, float x1, float y1) {
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(1);
    glColor3f(1.0f, 0.0f, 0.25f);
    corner(x0, y0);
    glColor3f(0.0f, 1.0f, 0.75f);
    corner(x1, y1);
    glEnd();
    seen_pixels();
}

static void lines(void) {
    static const float ENDS[10][4] = {
        {0.0f, 2.5f, 16.0f, 2.5f},   {16.0f, 4.5f, 0.0f, 4.5f},    {3.5f, 0.0f, 3.5f, 16.0f},    {5.5f, 16.0f, 5.5f, 0.0f},
        {1.25f, 6.5f, 13.75f, 6.5f}, {2.75f, 8.5f, 11.125f, 8.5f}, {0.0f, 3.25f, 16.0f, 9.75f},  {15.5f, 12.25f, 1.0f, 1.5f},
        {4.25f, 0.0f, 9.75f, 16.0f}, {0.5f, 14.5f, 14.5f, 0.5f},
    };
    int i;
    for (i = 0; i < 10; i++) {
        line("line", (DWORD)i);
        joined(ENDS[i][0], ENDS[i][1], ENDS[i][2], ENDS[i][3]);
    }
}

static void quad(float left, float bottom, float right, float top, const float (*colors)[3]) {
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glColor3fv(colors[0]);
    corner(left, bottom);
    glColor3fv(colors[1]);
    corner(right, bottom);
    glColor3fv(colors[2]);
    corner(right, top);
    glColor3fv(colors[3]);
    corner(left, top);
    glEnd();
    seen_pixels();
}

static void quads(void) {
    static const float CORNERS[4][3] = {{1.0f, 0.0f, 0.0f}, {0.0f, 1.0f, 0.0f}, {0.0f, 0.0f, 1.0f}, {1.0f, 1.0f, 1.0f}};
    static const float RAMP[4][3] = {{0.0f, 0.0f, 0.0f}, {1.0f, 0.5f, 0.25f}, {1.0f, 0.5f, 0.25f}, {0.0f, 0.0f, 0.0f}};
    quad(0.0f, 0.0f, 16.0f, 16.0f, CORNERS);
    quad(0.0f, 0.0f, 16.0f, 16.0f, RAMP);
    quad(1.25f, 2.5f, 14.75f, 13.125f, CORNERS);
    quad(0.0f, 0.0f, 10.0f, 12.0f, CORNERS);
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
    glViewport(0, 0, SIDE, SIDE);
    lines();
    quads();
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    put("gl2shade: exit\r\n");
    ExitProcess(42);
}
