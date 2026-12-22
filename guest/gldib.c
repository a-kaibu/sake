/*
 * DIB の面のバイトを、GL の消去・描き込み・読み取りがどう置くか。
 *
 * 面のビット数 (32・24・16・565・8・4、上から並ぶ 32) と、画素の型 (色・アルファの付いた色・色の番号) の組ごとに、面を模様で
 * 埋めてから行い、面のバイトを全て書き出す。
 *
 * - clear: はさみの内側だけを消す。残るバイトと、使わないビット。
 * - masked: 赤と青だけ (番号は二つのビットだけ) を消す。
 * - drawn: 左下に 3x2 の画像を描く。
 * - read: 模様に戻した面の画素を読む (このとき面のバイトは変わらない)。
 * - clipped: DC の切り取る領域を付けて消す。
 */
#include "glbits.h"

IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);

#define WIDTH 7
#define HEIGHT 5

static const BYTE IMAGE[3 * 2 * 4] = {0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC,
                                      0xDD, 0xEE, 0xFF, 0x00, 0x80, 0x40, 0x20, 0x10, 0x08, 0x04, 0x02, 0x01};

static void run(const char *name, int bits, BOOL is_565, int height, BYTE pixel_type, int alpha_bits) {
    static BYTE seen[WIDTH * HEIGHT * 4];
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc = gl_surface(bits, is_565, WIDTH, height, &bitmap, &pixels);
    int pitch = ((WIDTH * bits + 31) / 32) * 4;
    int size = pitch * HEIGHT;
    BOOL indexed = pixel_type == PFD_TYPE_COLORINDEX;
    HGLRC context;
    HRGN region;
    int i;
    put(name);
    put(indexed ? ".index" : alpha_bits > 0 ? ".alpha" : ".plain");
    line("", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, bits, pixel_type, alpha_bits));
    context = wglCreateContext(dc);
    line("made", (DWORD)wglMakeCurrent(dc, context));
    if (context == NULL) {
        return;
    }
    glDisable(GL_DITHER);

    wash(pixels, size);
    glEnable(GL_SCISSOR_TEST);
    glScissor(1, 1, 4, 3);
    glClearColor(0.25f, 0.5f, 0.75f, 1.0f);
    glClearIndex(9.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glFinish();
    dump("clear", pixels, pitch, HEIGHT);

    glDisable(GL_SCISSOR_TEST);
    glColorMask(1, 0, 1, 0);
    glIndexMask(6);
    glClearColor(1.0f, 1.0f, 0.625f, 0.125f);
    glClearIndex(5.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glFinish();
    dump("masked", pixels, pitch, HEIGHT);
    glColorMask(1, 1, 1, 1);
    glIndexMask(0xFFFFFFFFu);

    glDrawPixels(3, 2, indexed ? GL_COLOR_INDEX : GL_RGBA, GL_UNSIGNED_BYTE, IMAGE);
    glFinish();
    dump("drawn", pixels, pitch, HEIGHT);

    wash(pixels, size);
    for (i = 0; i < (int)sizeof seen; i++) {
        ((volatile BYTE *)seen)[i] = 0xCC;
    }
    glPixelStorei(0xD05, 1);
    glReadPixels(0, 0, WIDTH, HEIGHT, indexed ? GL_COLOR_INDEX : GL_RGBA, GL_UNSIGNED_BYTE, seen);
    dump("read", seen, indexed ? WIDTH : WIDTH * 4, HEIGHT);

    region = CreateRectRgn(0, 0, 3, 2);
    line("region", (DWORD)SelectClipRgn(dc, region));
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    glClearIndex(0.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glFinish();
    dump("clipped", pixels, pitch, HEIGHT);
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    wglDeleteContext(context);
}

static void surface(const char *name, int bits, BOOL is_565, int height) {
    run(name, bits, is_565, height, PFD_TYPE_RGBA, 0);
    run(name, bits, is_565, height, PFD_TYPE_RGBA, 8);
    run(name, bits, is_565, height, PFD_TYPE_COLORINDEX, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    surface("dib32", 32, FALSE, HEIGHT);
    surface("down32", 32, FALSE, -HEIGHT);
    surface("dib24", 24, FALSE, HEIGHT);
    surface("dib16", 16, FALSE, HEIGHT);
    surface("dib565", 16, TRUE, HEIGHT);
    surface("dib8", 8, FALSE, HEIGHT);
    surface("dib4", 4, FALSE, HEIGHT);
    ExitProcess(42);
}
