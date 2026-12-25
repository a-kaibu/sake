/*
 * 端数のある一色を、形とつなぎ方とディザごとに描いて、面に書く成分の丸め方を確かめるゲスト (opengl32 の「GDI Generic」)。
 *
 * 一行は、色・つなぎ方・ディザ・形の後の、面のメモリの画素と、GL_RGBA と GL_BGRA で読んだ画素。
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

static void corners(int shape) {
    if (shape == 0) {
        glRectf(-1.0f, -1.0f, 1.0f, 1.0f);
        return;
    }
    glBegin(shape == 1 ? 4 : shape == 2 ? 7 : shape == 3 ? 1 : 0);
    if (shape < 3) {
        glVertex2f(-1.0f, -1.0f);
        glVertex2f(1.0f, -1.0f);
        glVertex2f(1.0f, 1.0f);
        if (shape == 2) {
            glVertex2f(-1.0f, 1.0f);
        }
    } else if (shape == 3) {
        glVertex2f(-1.0f, -0.25f);
        glVertex2f(1.0f, -0.25f);
    } else {
        glVertex2f(-0.25f, -0.25f);
    }
    glEnd();
}

static void flats(DWORD bits) {
    static const float colors[2][4] = {{0.5f, 0.3f, 0.7f, 0.25f}, {0.1f, 0.9f, 0.2f, 0.6f}};
    HBITMAP bitmap;
    HDC dc = gl_surface(bits, FALSE, 4, 4, &bitmap, &pixels);
    DWORD color;
    DWORD shade;
    DWORD dithered;
    int shape;
    pick(dc, PFD_DRAW_TO_BITMAP, bits, PFD_TYPE_RGBA, 8);
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    for (color = 0; color < 2; color++) {
        for (shade = 0; shade < 2; shade++) {
            for (dithered = 0; dithered < 2; dithered++) {
                for (shape = 0; shape < 5; shape++) {
                    glShadeModel(shade ? 0x1D00 : 0x1D01);
                    if (dithered) {
                        glEnable(GL_DITHER);
                    } else {
                        glDisable(GL_DITHER);
                    }
                    glClear(GL_COLOR_BUFFER_BIT);
                    glColor4f(colors[color][0], colors[color][1], colors[color][2], colors[color][3]);
                    corners(shape);
                    put("flat ");
                    put_hex(bits);
                    put(" ");
                    put_hex(color);
                    put(" ");
                    put_hex(shade);
                    put(" ");
                    put_hex(dithered);
                    put(" ");
                    put_hex((DWORD)shape);
                    seen();
                    put("\r\n");
                }
            }
        }
    }
}

/* 線が面のアルファに何を書くかを、アルファが 0.8 の下地で、塗り方・頂点の色・引き方・向きごとに描く。 */
static void strokes(void) {
    static const float ends[3][4] = {{-1.0f, -0.25f, 1.0f, -0.25f}, {-0.25f, -1.0f, -0.25f, 1.0f}, {-1.0f, -1.0f, 1.0f, 1.0f}};
    HBITMAP bitmap;
    HDC dc = gl_surface(32, FALSE, 4, 4, &bitmap, &pixels);
    DWORD shade;
    DWORD mixed;
    DWORD way;
    DWORD to;
    pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8);
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glClearColor(0.0f, 0.0f, 0.0f, 0.8f);
    for (shade = 0; shade < 2; shade++) {
        for (mixed = 0; mixed < 2; mixed++) {
            for (way = 0; way < 6; way++) {
                for (to = 0; to < 3; to++) {
                    glShadeModel(shade ? 0x1D00 : 0x1D01);
                    glLineWidth(way == 1 ? 3.0f : 1.0f);
                    if (way == 2) {
                        glEnable(0x0B24);
                        glLineStipple(1, 0xFFFF);
                    }
                    if (way == 3) {
                        glEnable(0x0B71);
                    }
                    if (way == 4) {
                        glEnable(0x0BE2);
                        glBlendFunc(0x0302, 0x0303);
                    }
                    if (way == 5) {
                        glEnable(0x0B20);
                    }
                    glClear(GL_COLOR_BUFFER_BIT | 0x100);
                    glBegin(1);
                    glColor4f(0.5f, 0.3f, 0.7f, 0.25f);
                    glVertex2f(ends[to][0], ends[to][1]);
                    if (mixed) {
                        glColor4f(0.1f, 0.9f, 0.2f, 0.6f);
                    }
                    glVertex2f(ends[to][2], ends[to][3]);
                    glEnd();
                    glDisable(0x0B24);
                    glDisable(0x0B71);
                    glDisable(0x0BE2);
                    glDisable(0x0B20);
                    put("stroke ");
                    put_hex(shade);
                    put(" ");
                    put_hex(mixed);
                    put(" ");
                    put_hex(way);
                    put(" ");
                    put_hex(to);
                    seen();
                    put("\r\n");
                }
            }
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    flats(32);
    flats(16);
    strokes();
    put("glflat: exit\r\n");
    ExitProcess(42);
}
