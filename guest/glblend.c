/*
 * 混ぜて描く点・線・四角形の端数を、アルファのある面と無い面で確かめるゲスト (opengl32 の「GDI Generic」)。
 *
 * 一行は、アルファのビット数・混ぜ方・色・形の後の、面のメモリの画素と、GL_RGBA で読んだ画素。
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
}

/* 形 `shape` を画素 (1, 1) を通るように描く。0 は点、1 は線、2 は滑らかに塗る同じ色の線、3 は四角形。 */
static void draw(DWORD shape, const float *color) {
    glShadeModel(shape == 2 ? 0x1D01 : 0x1D00);
    glColor4f(color[0], color[1], color[2], color[3]);
    if (shape == 0) {
        glBegin(0);
        glVertex2f(-0.25f, -0.25f);
    } else if (shape < 3) {
        glBegin(1);
        glVertex2f(-1.0f, -0.25f);
        glVertex2f(1.0f, -0.25f);
    } else {
        glBegin(7);
        glVertex2f(-1.0f, -1.0f);
        glVertex2f(1.0f, -1.0f);
        glVertex2f(1.0f, 1.0f);
        glVertex2f(-1.0f, 1.0f);
    }
    glEnd();
}

static void blends(int alpha) {
    static const DWORD funcs[5][2] = {{0x302, 0x303}, {1, 1}, {1, 0}, {0x302, 1}, {0, 0x300}};
    static const float colors[3][4] = {
        {0.5f, 0.3f, 0.7f, 0.25f}, {0.1f, 0.9f, 0.2f, 0.6f}, {1.0f, 0.2f, 0.4f, 1.0f}
    };
    HBITMAP bitmap;
    HDC dc = gl_surface(32, FALSE, 4, 4, &bitmap, &pixels);
    DWORD func;
    DWORD color;
    DWORD shape;
    pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, alpha);
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glEnable(0x0BE2);
    for (func = 0; func < 5; func++) {
        glBlendFunc(funcs[func][0], funcs[func][1]);
        for (color = 0; color < 3; color++) {
            for (shape = 0; shape < 4; shape++) {
                glClearColor(0.25f, 0.55f, 0.75f, 0.45f);
                glClear(GL_COLOR_BUFFER_BIT);
                draw(shape, colors[color]);
                put("blend ");
                put_hex((DWORD)alpha);
                put(" ");
                put_hex(func);
                put(" ");
                put_hex(color);
                put(" ");
                put_hex(shape);
                seen();
                put("\r\n");
            }
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    blends(8);
    blends(0);
    put("glblend: exit\r\n");
    ExitProcess(42);
}
