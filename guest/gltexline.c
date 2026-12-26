/*
 * テクスチャを貼った線の座標と、画像の霧を確かめるゲスト (opengl32 の「GDI Generic」)。
 *
 * - lines.*: 16 段の明るさの 1 次元のテクスチャを置き換えで貼った線。画素の明るさが拾った画素を表す。
 * - image.*: 霧とテクスチャのある画像。
 */
#include "glbits.h"

#define WIDE 12
#define HIGH 8

static BYTE *pixels;

static void shown(const char *name) {
    glFinish();
    dump(name, pixels, WIDE * 4 * HIGH, 1);
}

static void segment(const char *name, const float *from, const float *to) {
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(1);
    glTexCoord2f(0.0f, 0.0f);
    glVertex4f(from[0] * from[2], from[1] * from[2], 0.0f, from[2]);
    glTexCoord2f(1.0f, 0.0f);
    glVertex4f(to[0] * to[2], to[1] * to[2], 0.0f, to[2]);
    glEnd();
    shown(name);
}

static void lines(void) {
    static const float ends[8][6] = {
        {0.0f, 2.5f, 1.0f, 12.0f, 2.5f, 1.0f},   {0.3f, 2.5f, 1.0f, 10.7f, 2.5f, 1.0f},  {10.7f, 2.5f, 1.0f, 0.3f, 2.5f, 1.0f},
        {1.6f, 1.2f, 1.0f, 9.4f, 6.8f, 1.0f},    {4.2f, 0.4f, 1.0f, 6.9f, 7.7f, 1.0f},   {0.5f, 0.5f, 1.0f, 11.5f, 6.5f, 1.0f},
        {0.3f, 2.5f, 1.0f, 10.7f, 2.5f, 3.0f},   {1.6f, 1.2f, 2.0f, 9.4f, 6.8f, 0.5f}
    };
    DWORD i;
    for (i = 0; i < 8; i++) {
        segment("lines.thin", ends[i], ends[i] + 3);
    }
    glLineWidth(3.0f);
    for (i = 0; i < 8; i++) {
        segment("lines.wide", ends[i], ends[i] + 3);
    }
    glLineWidth(1.0f);
}

static void images(void) {
    static const BYTE picture[4] = {200, 100, 50, 150};
    static const float fog[4] = {0.1f, 0.2f, 0.9f, 1.0f};
    static const DWORD modes[] = {0x2100, 0x2101, 0x1E01};
    DWORD mode;
    int lit;
    glFogfv(0xB66, fog);
    glFogi(0xB65, 0x2601);
    glFogf(0xB63, 1.0f);
    glFogf(0xB64, 7.0f);
    for (lit = 0; lit < 2; lit++) {
        for (mode = 0; mode < 3; mode++) {
            glTexEnvi(0x2300, 0x2200, (int)modes[mode]);
            if (lit) {
                glDisable(0xDE0);
            } else {
                glEnable(0xDE0);
            }
            glEnable(0xB60);
            glClear(GL_COLOR_BUFFER_BIT);
            glRasterPos3f(0.5f, 0.5f, -3.0f);
            glPixelZoom(3.0f, 3.0f);
            glDrawPixels(1, 1, 0x1908, 0x1401, picture);
            glDisable(0xB60);
            shown(lit ? "image.plain" : "image.worn");
        }
    }
}

void entry(void) {
    static BYTE ramp[64];
    HBITMAP bitmap;
    HDC dc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, WIDE, HIGH, &bitmap, &pixels);
    pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8);
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glDisable(GL_DITHER);
    glMatrixMode(0x1701);
    glLoadIdentity();
    glOrtho(0.0, WIDE, 0.0, HIGH, -8.0, 8.0);
    glMatrixMode(0x1700);
    for (i = 0; i < 16; i++) {
        ramp[i * 4] = (BYTE)(i * 16 + 8);
        ramp[i * 4 + 1] = (BYTE)(i * 16 + 8);
        ramp[i * 4 + 2] = (BYTE)(i * 16 + 8);
        ramp[i * 4 + 3] = 255;
    }
    glTexImage1D(0xDE0, 0, 4, 16, 0, 0x1908, 0x1401, ramp);
    glTexParameteri(0xDE0, 0x2801, 0x2600);
    glTexParameteri(0xDE0, 0x2800, 0x2600);
    glTexEnvi(0x2300, 0x2200, 0x1E01);
    glEnable(0xDE0);
    lines();
    images();
    put("gltexline: exit\r\n");
    ExitProcess(42);
}
