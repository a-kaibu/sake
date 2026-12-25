/*
 * 色の違う二頂点の平らな線の色の取り方と、混ぜる線の端数を、アルファのある面と無い面で確かめるゲスト (opengl32 の「GDI Generic」)。
 *
 * 一行は、アルファのビット数・引き方・向きの後の、面のメモリの画素と、GL_RGBA と GL_BGRA で読んだ画素。
 */
#include "glbits.h"

static BYTE *pixels;

static void seen(void) {
    DWORD read = 0;
    glFinish();
    put(" ");
    put_hex(((volatile DWORD *)pixels)[5]);
    glReadPixels(1, 1, 1, 1, 0x1908, 0x1401, &read);
    put(" ");
    put_hex(*(volatile DWORD *)&read);
    glReadPixels(1, 1, 1, 1, 0x80E1, 0x1401, &read);
    put(" ");
    put_hex(*(volatile DWORD *)&read);
}

/* 引き方 `way` の状態にする。0 はそのまま、他は画素ごとの演算を一つ入れる。 */
static void set_way(DWORD way, BOOL on) {
    static const int caps[] = {0, 0x0B71, 0x0B20, 0x0BE2, 0x0C11, 0x0B90, 0x0BC0};
    if (way != 0 && way < 7) {
        if (on) {
            glEnable(caps[way]);
        } else {
            glDisable(caps[way]);
        }
    }
    if (way == 3) {
        glBlendFunc(0x0302, 0x0303);
    }
    if (way >= 7) {
        glLineWidth(on ? 3.0f : 1.0f);
        if (on) {
            glEnable(way == 7 ? 0x0B71 : 0x0B20);
        } else {
            glDisable(way == 7 ? 0x0B71 : 0x0B20);
        }
    }
}

static void strokes(int alpha) {
    static const float ends[4][4] = {
        {-1.0f, -0.25f, 1.0f, -0.25f}, {1.0f, -0.25f, -1.0f, -0.25f}, {-0.25f, -1.0f, -0.25f, 1.0f}, {-1.0f, -1.0f, 1.0f, 1.0f}
    };
    HBITMAP bitmap;
    HDC dc = gl_surface(32, FALSE, 4, 4, &bitmap, &pixels);
    DWORD way;
    DWORD to;
    pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, alpha);
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glShadeModel(0x1D00);
    for (way = 0; way < 9; way++) {
        for (to = 0; to < 4; to++) {
            set_way(way, TRUE);
            glClear(GL_COLOR_BUFFER_BIT | 0x100 | 0x400);
            glBegin(1);
            glColor4f(0.5f, 0.3f, 0.7f, 0.25f);
            glVertex2f(ends[to][0], ends[to][1]);
            glColor4f(0.1f, 0.9f, 0.2f, 0.6f);
            glVertex2f(ends[to][2], ends[to][3]);
            glEnd();
            set_way(way, FALSE);
            put("stroke ");
            put_hex((DWORD)alpha);
            put(" ");
            put_hex(way);
            put(" ");
            put_hex(to);
            seen();
            put("\r\n");
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    strokes(8);
    strokes(0);
    put("glline: exit\r\n");
    ExitProcess(42);
}
