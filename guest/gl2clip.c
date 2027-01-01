/*
 * 切り取る面 (GL_CLIP_PLANE0 から 7) の数、状態、切った形の画素を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

#define SIDE 16

static const double PLANES[8][4] = {
    {1.0, 0.0, 0.0, 0.8125},   {-1.0, 0.0, 0.0, 0.875},  {0.0, 1.0, 0.0, 0.6875},   {0.0, -1.0, 0.0, 0.75},
    {1.0, 1.0, 0.0, 1.21875},  {-1.0, 1.0, 0.0, 1.3125}, {1.0, -0.5, 0.0, 0.90625}, {-1.0, -0.75, 0.0, 0.84375},
};

static void seen_pixels(void) {
    static DWORD seen[SIDE * SIDE];
    int i;
    glReadPixels(0, 0, SIDE, SIDE, GL_RGBA, GL_UNSIGNED_BYTE, seen);
    for (i = 0; i < SIDE * SIDE; i++) {
        seen[i] &= 0x00FFFFFFu;
    }
    dump("row", (const BYTE *)seen, SIDE * 4, SIDE);
}

static void shapes(void) {
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glColor3f(1.0f, 0.0f, 0.0f);
    glVertex2f(-1.0f, -1.0f);
    glColor3f(0.0f, 1.0f, 0.0f);
    glVertex2f(1.0f, -1.0f);
    glColor3f(0.0f, 0.0f, 1.0f);
    glVertex2f(1.0f, 1.0f);
    glColor3f(1.0f, 1.0f, 1.0f);
    glVertex2f(-1.0f, 1.0f);
    glEnd();
    seen_pixels();
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(1);
    glColor3f(1.0f, 0.0f, 0.0f);
    glVertex2f(-1.0f, -0.21875f);
    glColor3f(0.0f, 1.0f, 0.0f);
    glVertex2f(1.0f, 0.15625f);
    glColor3f(0.0f, 0.0f, 1.0f);
    glVertex2f(-0.15625f, -1.0f);
    glColor3f(1.0f, 1.0f, 1.0f);
    glVertex2f(0.21875f, 1.0f);
    glEnd();
    glBegin(0);
    glVertex2f(-0.9375f, -0.9375f);
    glVertex2f(0.0625f, 0.0625f);
    glVertex2f(0.9375f, 0.9375f);
    glEnd();
    seen_pixels();
}

static void state_of(int plane) {
    static double held[4];
    int i;
    for (i = 0; i < 4; i++) {
        held[i] = -1.0;
    }
    line("plane", (DWORD)plane);
    line(" on", (DWORD)glIsEnabled(0x3000 + plane));
    line(" query error", glGetError());
    glGetClipPlane(0x3000 + plane, held);
    line(" get error", glGetError());
    for (i = 0; i < 4; i++) {
        float narrow = (float)held[i];
        value(" part", *(DWORD *)&narrow);
    }
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    int i;
    static int held[2];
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
    glGetIntegerv(0x0D32, held);
    value("planes", (DWORD)held[0]);
    /* 面を入れないときの絵。 */
    shapes();
    for (i = 0; i <= 8; i++) {
        line("index", (DWORD)i);
        glClipPlane(0x3000 + i, PLANES[i & 7]);
        line(" set error", glGetError());
        glEnable(0x3000 + i);
        line(" enable error", glGetError());
        state_of(i);
    }
    /* 全部の面を入れて描く。 */
    shapes();
    /* 後ろの 2 枚だけ。 */
    for (i = 0; i < 6; i++) {
        glDisable(0x3000 + i);
    }
    shapes();
    /* glPushAttrib (GL_TRANSFORM_BIT と GL_ENABLE_BIT) で戻るか。 */
    glPushAttrib(0x1000);
    glDisable(0x3006);
    glDisable(0x3007);
    glClipPlane(0x3007, PLANES[0]);
    glPopAttrib();
    state_of(6);
    state_of(7);
    glPushAttrib(0x2000);
    glDisable(0x3006);
    glDisable(0x3007);
    glPopAttrib();
    state_of(6);
    state_of(7);
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    put("gl2clip: exit\r\n");
    ExitProcess(42);
}
