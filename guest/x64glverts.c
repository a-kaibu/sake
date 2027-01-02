/*
 * 引数の型ごとに形の違う glRasterPos と glVertex の値の受け渡し。ラスタの位置は glGetFloatv で読み、頂点は点を一つずつ
 * 描いて画素と奥行きで読む。x64 では小数が XMM レジスタとスタックで渡る。glGetDoublev と wglSetPixelFormat も呼ぶ。
 */
#include "glbits.h"
#include "wgl.h"

#define GL_DEPTH_TEST 0x0B71u
#define GL_POINTS 0u
#define GL_CURRENT_RASTER_POSITION 0x0B07u

static DWORD bits_of(float value) {
    union {
        float value;
        DWORD bits;
    } both;
    both.value = value;
    return both.bits;
}

static void position(const char *name) {
    float held[4] = {0, 0, 0, 0};
    int i;
    glGetFloatv(GL_CURRENT_RASTER_POSITION, held);
    line(name, glGetError());
    for (i = 0; i < 4; i++) {
        line(" at", bits_of(held[i]));
    }
}

/* 描いた一つの点の画素の番号と、その奥行き。 */
static void drawn(const char *name) {
    static DWORD colors[64 * 64];
    float depth = 0;
    int i;
    glReadPixels(0, 0, 64, 64, GL_RGBA, GL_UNSIGNED_BYTE, colors);
    line(name, glGetError());
    for (i = 0; i < 64 * 64; i++) {
        if (colors[i] & 0x00FFFFFFu) {
            glReadPixels(i % 64, i / 64, 1, 1, GL_DEPTH_COMPONENT, GL_FLOAT, &depth);
            line(" pixel", (DWORD)i);
            line(" depth", bits_of(depth));
        }
    }
}

void entry(void) {
    static double held[16];
    HBITMAP bitmap;
    HBITMAP second;
    BYTE *pixels;
    HDC dc;
    HDC other;
    PIXELFORMATDESCRIPTOR want;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 64, 64, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glViewport(0, 0, 64, 64);
    glEnable(GL_DEPTH_TEST);
    glOrtho(-16.0, 16.0, -16.0, 16.0, -16.0, 16.0);
    glRasterPos2d(1.25, -2.5);
    position("glRasterPos2d");
    { static const double v[] = {2.25, -3.5}; glRasterPos2dv(v); }
    position("glRasterPos2dv");
    { static const float v[] = {3.25f, -4.5f}; glRasterPos2fv(v); }
    position("glRasterPos2fv");
    { static const int v[] = {4, -5}; glRasterPos2iv(v); }
    position("glRasterPos2iv");
    glRasterPos2s(5, -6);
    position("glRasterPos2s");
    { static const short v[] = {6, -2}; glRasterPos2sv(v); }
    position("glRasterPos2sv");
    glRasterPos3d(7.25, -3.5, 3.125);
    position("glRasterPos3d");
    { static const double v[] = {1.25, -4.5, 4.125}; glRasterPos3dv(v); }
    position("glRasterPos3dv");
    { static const float v[] = {2.25f, -5.5f, 5.125f}; glRasterPos3fv(v); }
    position("glRasterPos3fv");
    glRasterPos3i(3, -6, 3);
    position("glRasterPos3i");
    { static const int v[] = {4, -2, 4}; glRasterPos3iv(v); }
    position("glRasterPos3iv");
    glRasterPos3s(5, -3, 5);
    position("glRasterPos3s");
    { static const short v[] = {6, -4, 3}; glRasterPos3sv(v); }
    position("glRasterPos3sv");
    glRasterPos4d(7.25, -5.5, 4.125, 2.0);
    position("glRasterPos4d");
    { static const double v[] = {1.25, -6.5, 5.125, 2.0}; glRasterPos4dv(v); }
    position("glRasterPos4dv");
    glRasterPos4i(2, -2, 3, 2);
    position("glRasterPos4i");
    { static const int v[] = {3, -3, 4, 2}; glRasterPos4iv(v); }
    position("glRasterPos4iv");
    glRasterPos4s(4, -4, 5, 2);
    position("glRasterPos4s");
    { static const short v[] = {5, -5, 3, 2}; glRasterPos4sv(v); }
    position("glRasterPos4sv");
    glGetDoublev(0x0BA7u, held);
    line("projection", glGetError());
    for (i = 0; i < 16; i++) {
        line(" at", bits_of((float)held[i]));
    }
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    glVertex2d(1.25, -2.5);
    glEnd();
    drawn("glVertex2d");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    { static const double v[] = {2.25, -3.5}; glVertex2dv(v); }
    glEnd();
    drawn("glVertex2dv");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    { static const float v[] = {3.25f, -4.5f}; glVertex2fv(v); }
    glEnd();
    drawn("glVertex2fv");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    { static const int v[] = {4, -5}; glVertex2iv(v); }
    glEnd();
    drawn("glVertex2iv");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    glVertex2s(5, -6);
    glEnd();
    drawn("glVertex2s");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    { static const short v[] = {6, -2}; glVertex2sv(v); }
    glEnd();
    drawn("glVertex2sv");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    glVertex3d(7.25, -3.5, 3.125);
    glEnd();
    drawn("glVertex3d");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    { static const double v[] = {1.25, -4.5, 4.125}; glVertex3dv(v); }
    glEnd();
    drawn("glVertex3dv");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    { static const float v[] = {2.25f, -5.5f, 5.125f}; glVertex3fv(v); }
    glEnd();
    drawn("glVertex3fv");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    glVertex3i(3, -6, 3);
    glEnd();
    drawn("glVertex3i");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    { static const int v[] = {4, -2, 4}; glVertex3iv(v); }
    glEnd();
    drawn("glVertex3iv");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    glVertex3s(5, -3, 5);
    glEnd();
    drawn("glVertex3s");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    { static const short v[] = {6, -4, 3}; glVertex3sv(v); }
    glEnd();
    drawn("glVertex3sv");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    glVertex4d(7.25, -5.5, 4.125, 2.0);
    glEnd();
    drawn("glVertex4d");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    { static const double v[] = {1.25, -6.5, 5.125, 2.0}; glVertex4dv(v); }
    glEnd();
    drawn("glVertex4dv");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    glVertex4i(2, -2, 3, 2);
    glEnd();
    drawn("glVertex4i");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    { static const int v[] = {3, -3, 4, 2}; glVertex4iv(v); }
    glEnd();
    drawn("glVertex4iv");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    glVertex4s(4, -4, 5, 2);
    glEnd();
    drawn("glVertex4s");
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glBegin(GL_POINTS);
    { static const short v[] = {5, -5, 3, 2}; glVertex4sv(v); }
    glEnd();
    drawn("glVertex4sv");
    other = gl_surface(32, FALSE, 8, 8, &second, &pixels);
    for (i = 0; i < (int)sizeof want; i++) {
        ((volatile BYTE *)&want)[i] = 0;
    }
    want.size = sizeof want;
    want.version = 1;
    want.flags = PFD_SUPPORT_OPENGL | PFD_DRAW_TO_BITMAP;
    want.color_bits = 32;
    i = ChoosePixelFormat(other, &want);
    line("set", (DWORD)wglSetPixelFormat(other, i, &want));
    line("got", (DWORD)(GetPixelFormat(other) == i));
    put("x64glverts: exit\r\n");
    ExitProcess(42);
}
