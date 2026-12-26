/*
 * テクスチャの形式と合わせ方ごとに、描く画素の色を確かめるゲスト (opengl32 の「GDI Generic」)。
 *
 * 一行は、形式・合わせ方・形の後の、面のメモリの画素と、GL_RGBA で読んだ画素。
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

/* 形 `shape` を画素 (1, 1) を通るように描く。0 は四角形、1 は線、2 はラスタの位置の画像。 */
static void draw(DWORD shape) {
    static const BYTE picture[4] = {120, 60, 240, 90};
    glColor4f(0.8f, 0.4f, 0.2f, 0.6f);
    glTexCoord2f(0.5f, 0.5f);
    if (shape == 0) {
        glBegin(7);
        glVertex2f(-1.0f, -1.0f);
        glVertex2f(1.0f, -1.0f);
        glVertex2f(1.0f, 1.0f);
        glVertex2f(-1.0f, 1.0f);
        glEnd();
    } else if (shape == 1) {
        glBegin(1);
        glVertex2f(-1.0f, -0.25f);
        glVertex2f(1.0f, -0.25f);
        glEnd();
    } else {
        glRasterPos2f(-0.5f, -0.5f);
        glDrawPixels(1, 1, 0x1908, 0x1401, picture);
    }
}

void entry(void) {
    static const DWORD inner[] = {0x803C, 1, 2, 0x8049, 3, 4};
    static const DWORD modes[] = {0x2100, 0x2101, 0xBE2, 0x1E01};
    static const BYTE texel[4] = {200, 100, 50, 150};
    static const float constant[4] = {0.1f, 0.9f, 0.3f, 0.7f};
    HBITMAP bitmap;
    HDC dc;
    DWORD format;
    DWORD mode;
    DWORD shape;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 4, 4, &bitmap, &pixels);
    pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8);
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glDisable(GL_DITHER);
    glEnable(0xDE1);
    glTexParameteri(0xDE1, 0x2801, 0x2600);
    glTexParameteri(0xDE1, 0x2800, 0x2600);
    glTexEnvfv(0x2300, 0x2201, constant);
    for (format = 0; format < 6; format++) {
        glTexImage2D(0xDE1, 0, (int)inner[format], 1, 1, 0, 0x1908, 0x1401, texel);
        for (mode = 0; mode < 4; mode++) {
            glTexEnvi(0x2300, 0x2200, (int)modes[mode]);
            for (shape = 0; shape < 3; shape++) {
                glClear(GL_COLOR_BUFFER_BIT);
                draw(shape);
                put("decal ");
                put_hex(format);
                put(" ");
                put_hex(mode);
                put(" ");
                put_hex(shape);
                seen();
                put("\r\n");
            }
        }
    }
    put("gldecal: exit\r\n");
    ExitProcess(42);
}
