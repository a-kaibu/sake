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

/* 端の色と、座標の割る数と、拾う長さ `span` を指定した線。 */
static void tinted(const char *name, const float *from, const float *to, float span, float last) {
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(1);
    glColor4f(1.0f, 0.3f, 0.2f, 1.0f);
    glTexCoord4f(0.0f, 0.0f, 0.0f, 1.0f);
    glVertex2f(from[0], from[1]);
    glColor4f(0.1f, 0.9f, 0.6f, 1.0f);
    glTexCoord4f(span * last, 0.0f, 0.0f, last);
    glVertex2f(to[0], to[1]);
    glEnd();
    shown(name);
}

static void shades(void) {
    static const float ends[4][4] = {
        {0.3f, 2.5f, 10.7f, 2.5f}, {10.7f, 2.5f, 0.3f, 2.5f}, {1.6f, 1.2f, 9.4f, 6.8f}, {4.2f, 0.4f, 6.9f, 7.7f}
    };
    static const float spans[4] = {0.25f, 0.7f, 1.0f, 3.0f};
    DWORD i;
    DWORD k;
    glShadeModel(0x1D01);
    glTexEnvi(0x2300, 0x2200, 0x2100);
    for (i = 0; i < 4; i++) {
        tinted("lines.tint", ends[i], ends[i] + 2, 1.0f, 1.0f);
    }
    glTexEnvi(0x2300, 0x2200, 0x1E01);
    glTexParameteri(0xDE0, 0x2800, 0x2601);
    for (i = 0; i < 4; i++) {
        for (k = 0; k < 4; k++) {
            tinted("lines.rate", ends[i], ends[i] + 2, spans[k], 1.0f);
        }
    }
    glTexParameteri(0xDE0, 0x2800, 0x2600);
    for (i = 0; i < 4; i++) {
        tinted("lines.over", ends[i], ends[i] + 2, 1.0f, 3.0f);
    }
    glShadeModel(0x1D00);
    glColor4f(1.0f, 1.0f, 1.0f, 1.0f);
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
    shades();
    images();
    put("gltexline: exit\r\n");
    ExitProcess(42);
}
