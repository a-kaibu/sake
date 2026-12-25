/*
 * アルファを持たない 32 ビットの面で、テクスチャを貼った描画の後に読むアルファを確かめるゲスト (opengl32 の「GDI Generic」)。
 *
 * 一行は、テクスチャの中の形式・合わせ方・描くときの色のアルファの後の、面のメモリの画素と、テクスチャを有効・無効にして読んだ画素。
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

static void draw(DWORD internal, int env, float alpha, BOOL textured) {
    static BYTE texels[16];
    float dry = 0.5f;
    int i;
    for (i = 0; i < 16; i += 4) {
        ((volatile BYTE *)texels)[i] = 0x10;
        ((volatile BYTE *)texels)[i + 1] = 0x20;
        ((volatile BYTE *)texels)[i + 2] = 0x33;
        ((volatile BYTE *)texels)[i + 3] = 0x80;
    }
    glTexParameteri(0xDE1, 0x2801, 0x2600);
    glTexParameteri(0xDE1, 0x2800, 0x2600);
    glTexImage2D(0xDE1, 0, internal, 2, 2, 0, 0x1908, 0x1401, texels);
    glTexEnvi(0x2300, 0x2200, env);
    if (textured) {
        glEnable(0xDE1);
    }
    glColor4f(1.0f, 0.5f, dry, alpha);
    glRectf(-1.0f, -1.0f, 1.0f, 1.0f);
    seen();
    glDisable(0xDE1);
    seen();
}

/* 端数のある色を、形とつなぎ方とディザごとに描く。 */
static void flats(void) {
    DWORD shade;
    DWORD dithered;
    DWORD shape;
    for (shade = 0; shade < 2; shade++) {
        for (dithered = 0; dithered < 2; dithered++) {
            for (shape = 0; shape < 3; shape++) {
                glShadeModel(shade ? 0x1D00 : 0x1D01);
                if (dithered) {
                    glEnable(GL_DITHER);
                } else {
                    glDisable(GL_DITHER);
                }
                glClear(GL_COLOR_BUFFER_BIT);
                glColor4f(0.5f, 0.3f, 0.7f, 0.25f);
                if (shape == 0) {
                    glRectf(-1.0f, -1.0f, 1.0f, 1.0f);
                } else {
                    glBegin(shape == 1 ? 4 : 7);
                    glVertex2f(-1.0f, -1.0f);
                    glVertex2f(1.0f, -1.0f);
                    glVertex2f(1.0f, 1.0f);
                    if (shape == 2) {
                        glVertex2f(-1.0f, 1.0f);
                    }
                    glEnd();
                }
                put("flat");
                put(" ");
                put_hex(shade);
                put(" ");
                put_hex(dithered);
                put(" ");
                put_hex(shape);
                seen();
                put("\r\n");
            }
        }
    }
}

void entry(void) {
    static const DWORD internals[] = {3, 4, 0x1907, 0x1908, 0x1906, 0x1909};
    static const int envs[] = {0x1E01, 0x2100, 0x2101};
    HBITMAP bitmap;
    HDC dc;
    DWORD i;
    DWORD e;
    DWORD a;
    DWORD t;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 4, 4, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glDisable(GL_DITHER);
    for (i = 0; i < 6; i++) {
        for (e = 0; e < 3; e++) {
            for (a = 0; a < 2; a++) {
                for (t = 0; t < 2; t++) {
                    if (envs[e] == 0x2101 && internals[i] != 3 && internals[i] != 4 && internals[i] != 0x1907 && internals[i] != 0x1908) {
                        continue;
                    }
                    put("alpha");
                    put(" ");
                    put_hex(internals[i]);
                    put(" ");
                    put_hex(envs[e]);
                    put(" ");
                    put_hex(a);
                    put(" ");
                    put_hex(t);
                    draw(internals[i], envs[e], a ? 0.25f : 1.0f, (BOOL)t);
                    put(" ");
                    put_hex(glGetError());
                    put("\r\n");
                }
            }
        }
    }
    flats();
    put("glalpha: exit\r\n");
    ExitProcess(42);
}
