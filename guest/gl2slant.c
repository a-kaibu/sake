/*
 * 傾いた太さ 1 の線が、どの画素を点けるかを確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

/* 画素 (24, 24) の中心から (ox, oy) / 256 の点を終わりの端とする、向き (dx, dy) の線を描いて、その画素が点くかを出す。 */
static int lit(int ox, int oy, int dx, int dy) {
    static DWORD seen;
    float x1 = (float)(24 * 256 + 128 + ox) / 256.0f;
    float y1 = (float)(24 * 256 + 128 + oy) / 256.0f;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(1);
    glVertex2f((x1 - (float)dx) / 32.0f - 1.0f, (y1 - (float)dy) / 32.0f - 1.0f);
    glVertex2f(x1 / 32.0f - 1.0f, y1 / 32.0f - 1.0f);
    glEnd();
    glReadPixels(24, 24, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, &seen);
    return (seen & 0x00FFFFFFu) != 0;
}

/* 終わりの端を画素の中で 1/16 ずつ動かし、その画素が点くかの図を向きごとに出す。行は下から。 */
static void all(void) {
    static const int WAY[12][2] = {{6, 2}, {6, -2}, {-6, 2}, {-6, -2}, {2, 6}, {-2, 6}, {2, -6}, {-2, -6}, {4, 4}, {4, -4}, {-4, 4}, {-4, -4}};
    static char row[19];
    int way, x, y;
    for (way = 0; way < 12; way++) {
        line("way", (DWORD)way);
        for (y = 0; y < 16; y++) {
            for (x = 0; x < 16; x++) {
                row[x] = lit(x * 16 - 128, y * 16 - 128, WAY[way][0], WAY[way][1]) ? '#' : '.';
            }
            row[16] = '\r';
            row[17] = '\n';
            row[18] = 0;
            put(row);
        }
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
