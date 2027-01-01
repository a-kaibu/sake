/*
 * 傾いた太さ 1 の線が、どの画素を点けるかを確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

#define SIDE 48

static void drawn(float x0, float y0, float x1, float y1) {
    static DWORD seen[SIDE * SIDE];
    DWORD count = 0;
    int i;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(1);
    glVertex2f(x0 / 32.0f - 1.0f, y0 / 32.0f - 1.0f);
    glVertex2f(x1 / 32.0f - 1.0f, y1 / 32.0f - 1.0f);
    glEnd();
    glReadPixels(0, 0, SIDE, SIDE, GL_RGBA, GL_UNSIGNED_BYTE, seen);
    for (i = 0; i < SIDE * SIDE; i++) {
        if (seen[i] & 0x00FFFFFFu) {
            line("lit", (DWORD)((i % SIDE) * 100 + i / SIDE));
            count++;
        }
    }
    line("count", count);
}

static DWORD state = 1;

static int below(DWORD bound) {
    state = state * 1664525u + 1013904223u;
    return (int)((state >> 16) % bound);
}

/* 1/256 画素の格子の線を、始点と長さを乱数で決めて描く。4 本に 1 本は 1/4 画素の格子 (菱形の辺と頂点に重なりやすい)。 */
static void all(void) {
    int at;
    for (at = 0; at < 256; at++) {
        int step = (at & 3) == 3 ? 64 : 1;
        int x0 = (3072 + below(6144)) / step * step;
        int y0 = (3072 + below(6144)) / step * step;
        int x1 = x0 + (below(4096) - 2048) / step * step;
        int y1 = y0 + (below(4096) - 2048) / step * step;
        line("case", (DWORD)at);
        drawn((float)x0 / 256.0f, (float)y0 / 256.0f, (float)x1 / 256.0f, (float)y1 / 256.0f);
    }
}

IMPORT void *WINAPI wglGetProcAddress(const char *name);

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
    all();
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    put("gl2slant: exit\r\n");
    ExitProcess(42);
}
