#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
// GdipDrawImageRectI の双線形の拡大縮小と、始まりの位置を変えた最近傍の拡大縮小。画素の全体のハッシュを出す。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectI(GPOBJ g, GPOBJ image, int x, int y, int width, int height);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetCompositingMode(GPOBJ g, int mode);

static const DWORD KINDS[6] = {0x26200a, 0xe200b, 0x22009, 0x21808, 0x21006, 0x61007};
static unsigned char source[5 * 32], canvas[48 * 256];

// 色の並び `f` の 7×5 の模様の絵。
static GPOBJ picture(int f) {
    GPOBJ made = 0;
    int i;
    for (i = 0; i < 5 * 32; i++) source[i] = (unsigned char)(i * 53 + (i >> 3) * 29 + 7);
    GdipCreateBitmapFromScan0(7, 5, f < 3 ? 28 : f == 3 ? 24 : 16, KINDS[f], (PIXEL_BYTE *)source, &made);
    return made;
}

// 色の並び `d` の 64×48 の描く先に、始まり (x, y) と大きさ (w, h) で絵 `from` を描いてハッシュを出す。
static void one(const char *name, DWORD index, GPOBJ from, int d, int interpolation, int mode, const int *rect) {
    GPOBJ image = 0, g = 0;
    DWORD sum = 2166136261u, status;
    int i;
    for (i = 0; i < 48 * 256; i++) canvas[i] = (unsigned char)(i * 37 + (i >> 8) * 11 + 3);
    GdipCreateBitmapFromScan0(64, 48, d < 3 ? 256 : d == 3 ? 192 : 128, KINDS[d], (PIXEL_BYTE *)canvas, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipSetInterpolationMode(g, interpolation);
    GdipSetCompositingMode(g, mode);
    status = GdipDrawImageRectI(g, from, rect[0], rect[1], rect[2], rect[3]);
    for (i = 0; i < 48 * 256; i++) sum = (sum ^ canvas[i]) * 16777619u;
    say(name); say(" "); say_hex(index); say(" "); say_status(status); say(" "); say_hex(sum); end_line();
    GdipDeleteGraphics(g);
    GdipDisposeImage(image);
}

void entry(void) {
    static const int MODES[4] = {0, 1, 3, 5};
    static const int SIZES[10] = {1, 2, 3, 5, 10, 12, 13, 19, 21, 29};
    static const int CORNERS[10] = {-9, -3, 0, 1, 2, 3, 5, 10, 17, 30};
    DWORD token; int m, s, t, f, d;
    GPOBJ from;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    from = picture(0);
    // 大きさの組
    for (s = 0; s < 10; s++) for (t = 0; t < 10; t++) {
        const int rect[4] = {2, 3, SIZES[s], SIZES[t]};
        one("s", (DWORD)(s << 4 | t), from, 0, 3, 0, rect);
    }
    // 始まりの位置と補間の指定
    for (m = 0; m < 4; m++) for (s = 0; s < 10; s++) for (t = 0; t < 6; t++) {
        const int rect[4] = {CORNERS[s], CORNERS[(s + t) % 10], SIZES[t + 3], SIZES[9 - t]};
        one("c", (DWORD)(m << 8 | s << 4 | t), from, 0, MODES[m], 0, rect);
    }
    GdipDisposeImage(from);
    // 元の絵と描く先の色の並びと合成
    for (f = 0; f < 6; f++) for (d = 0; d < 5; d++) for (m = 0; m < 2; m++) {
        const int rect[4] = {3, 2, 23, 17};
        from = picture(f);
        one("f", (DWORD)(f << 8 | d << 4 | m), from, d, 3, m, rect);
        GdipDisposeImage(from);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
