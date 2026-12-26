/*
 * テクスチャの形式と合わせ方ごとに、描く画素の色を確かめるゲスト (opengl32 の「GDI Generic」)。
 *
 * fog は霧を掛けた同じ組、bare はテクスチャを切った霧。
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

/* 形 `shape` を画素 (1, 1) を通るように描く。0 は四角形、1 は線、2 はラスタの位置の画像、3 はビットマップ、4 は面からの写し。 */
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
    } else if (shape == 2) {
        glRasterPos2f(-0.5f, -0.5f);
        glDrawPixels(1, 1, 0x1908, 0x1401, picture);
    } else if (shape == 3) {
        static const BYTE bits[8] = {0xC0, 0, 0, 0, 0xC0, 0, 0, 0};
        glRasterPos2f(-0.5f, -0.5f);
        glBitmap(2, 2, 0.5f, 0.5f, 0.0f, 0.0f, bits);
    } else {
        glClearColor(0.5f, 0.2f, 0.8f, 0.4f);
        glClear(GL_COLOR_BUFFER_BIT);
        glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
        glRasterPos2f(-0.5f, -0.5f);
        glCopyPixels(1, 1, 1, 1, 0x1800);
    }
}

static void table(const char *name, const BYTE *texel) {
    static const DWORD inner[] = {0x803C, 1, 2, 0x8049, 3, 4};
    static const DWORD modes[] = {0x2100, 0x2101, 0xBE2, 0x1E01};
    DWORD format;
    DWORD mode;
    DWORD shape;
    for (format = 0; format < 6; format++) {
        glTexImage2D(0xDE1, 0, (int)inner[format], 1, 1, 0, 0x1908, 0x1401, texel);
        for (mode = 0; mode < 4; mode++) {
            glTexEnvi(0x2300, 0x2200, (int)modes[mode]);
            for (shape = 0; shape < 5; shape++) {
                glClear(GL_COLOR_BUFFER_BIT);
                draw(shape);
                put(name);
                put(" ");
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
}

void entry(void) {
    static const BYTE texel[4] = {200, 100, 50, 150};
    static const float constant[4] = {0.1f, 0.9f, 0.3f, 0.7f};
    HBITMAP bitmap;
    HDC dc;
    static const float haze[4] = {0.9f, 0.1f, 0.3f, 1.0f};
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
    table("decal", texel);
    /* 目からの距離 0.5 で、霧が半分残る。 */
    glEnable(0xB60);
    glFogi(0xB65, 0x2601);
    glFogf(0xB63, 0.0f);
    glFogf(0xB64, 1.0f);
    glFogfv(0xB66, haze);
    glTranslatef(0.0f, 0.0f, -0.5f);
    table("fog", texel);
    glDisable(0xDE1);
    for (shape = 0; shape < 5; shape++) {
        glClear(GL_COLOR_BUFFER_BIT);
        draw(shape);
        put("bare ");
        put_hex(shape);
        seen();
        put("\r\n");
    }
    put("gldecal: exit\r\n");
    ExitProcess(42);
}
