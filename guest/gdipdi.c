#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
// GdipDrawImage・I・Rect・RectI の画素。模様の絵 (7×5) を 24×16 の絵に描き、画素の全体のハッシュを出す。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImage(GPOBJ g, GPOBJ image, REAL x, REAL y);
IMPORT DWORD WINAPI GdipDrawImageI(GPOBJ g, GPOBJ image, int x, int y);
IMPORT DWORD WINAPI GdipDrawImageRect(GPOBJ g, GPOBJ image, REAL x, REAL y, REAL width, REAL height);
IMPORT DWORD WINAPI GdipDrawImageRectI(GPOBJ g, GPOBJ image, int x, int y, int width, int height);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetCompositingMode(GPOBJ g, int mode);

static const DWORD KINDS[6] = {0x26200a, 0xe200b, 0x22009, 0x21808, 0x21006, 0x61007};
static unsigned char source[5 * 32], canvas[16 * 96];

// 色の並び `f` の 7×5 の模様の絵。
static GPOBJ picture(int f) {
    GPOBJ made = 0;
    int i;
    for (i = 0; i < 5 * 32; i++) source[i] = (unsigned char)(i * 53 + (i >> 3) * 29 + 7);
    GdipCreateBitmapFromScan0(7, 5, f < 3 ? 28 : f == 3 ? 24 : 16, KINDS[f], (PIXEL_BYTE *)source, &made);
    return made;
}

// 色の並び `f` の 24×16 の描く先を作り、描き方 `interpolation` と合成 `mode` を決める。
static GPOBJ target(int f, int interpolation, int mode, GPOBJ *image) {
    GPOBJ g = 0;
    int i;
    for (i = 0; i < 16 * 96; i++) canvas[i] = (unsigned char)(i * 37 + (i >> 5) * 11 + 3);
    *image = 0;
    GdipCreateBitmapFromScan0(24, 16, f < 3 ? 96 : f == 3 ? 72 : 48, KINDS[f], (PIXEL_BYTE *)canvas, image);
    GdipGetImageGraphicsContext(*image, &g);
    GdipSetInterpolationMode(g, interpolation);
    GdipSetCompositingMode(g, mode);
    return g;
}

static void report(const char *name, DWORD index, DWORD status) {
    DWORD sum = 2166136261u;
    int i;
    for (i = 0; i < 16 * 96; i++) sum = (sum ^ canvas[i]) * 16777619u;
    say(name); say(" "); say_hex(index); say(" "); say_status(status); say(" "); say_hex(sum); end_line();
}

void entry(void) {
    static const int MODES[4] = {0, 3, 5, 7};
    static const int SIZES[10] = {1, 2, 3, 5, 7, 10, 13, 14, 19, 21};
    static const int PLACES[4][2] = {{2, 2}, {-3, -2}, {20, 13}, {0, 0}};
    DWORD token; int m, s, t, p, f, d;
    GPOBJ image = 0, g, from;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    // 拡大縮小なし。補間の種類と位置
    from = picture(0);
    for (m = 0; m < 4; m++) for (p = 0; p < 4; p++) {
        DWORD st;
        g = target(0, MODES[m], 0, &image);
        st = GdipDrawImageI(g, from, PLACES[p][0], PLACES[p][1]);
        report("a", (DWORD)(m << 4 | p), st);
        GdipDeleteGraphics(g);
    }
    // 最近傍の拡大と縮小
    for (s = 0; s < 10; s++) for (t = 0; t < 10; t++) {
        DWORD st;
        g = target(0, 5, 0, &image);
        st = GdipDrawImageRectI(g, from, 2, 1, SIZES[s], SIZES[t]);
        report("n", (DWORD)(s << 4 | t), st);
        GdipDeleteGraphics(g);
    }
    for (p = 0; p < 4; p++) {
        DWORD st;
        g = target(0, 5, 0, &image);
        st = GdipDrawImageRectI(g, from, PLACES[p][0], PLACES[p][1], 17, 11);
        report("p", (DWORD)p, st);
        GdipDeleteGraphics(g);
    }
    // 元の絵の色の並びと描く先の色の並びと合成
    for (f = 0; f < 6; f++) for (d = 0; d < 5; d++) for (m = 0; m < 2; m++) for (s = 0; s < 2; s++) {
        DWORD st;
        from = picture(f);
        g = target(d, 5, m, &image);
        st = s == 0 ? GdipDrawImageI(g, from, 3, 2) : GdipDrawImageRectI(g, from, 1, 1, 15, 12);
        report("f", (DWORD)(f << 12 | d << 8 | m << 4 | s), st);
        GdipDeleteGraphics(g);
    }
    // 小数の引数 (整数の値) と、できない呼び方
    from = picture(0);
    g = target(0, 3, 0, &image);
    report("r", 0, GdipDrawImage(g, from, 0x40000000, 0x40400000));
    report("r", 1, GdipDrawImageRect(g, from, 0x40000000, 0x40400000, 0x40e00000, 0x40a00000));
    GdipDeleteGraphics(g);
    g = target(0, 5, 0, &image);
    report("r", 2, GdipDrawImageRect(g, from, 0x3f800000, 0x3f800000, 0x41600000, 0x41200000));
    report("e", 0, GdipDrawImageI(0, from, 0, 0));
    report("e", 1, GdipDrawImageI(g, 0, 0, 0));
    report("e", 2, GdipDrawImageRectI(g, from, 0, 0, 0, 5));
    report("e", 3, GdipDrawImageRectI(g, from, 0, 0, 7, 0));
    report("e", 4, GdipDrawImageRectI(0, from, 0, 0, 7, 5));
    {
        BITMAPDATA data;
        DWORD locked = GdipBitmapLockBits(from, 0, 1, 0x26200a, &data);
        report("e", 5, locked);
        report("e", 6, GdipDrawImageI(g, from, 0, 0));
        GdipBitmapUnlockBits(from, &data);
        report("e", 7, GdipDrawImageI(g, from, 0, 0));
    }
    GdipDeleteGraphics(g);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
