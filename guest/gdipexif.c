/* 密度と Exif の解像度を持つ JPEG を読んだ絵の、大きさ・旗と、大きさを省いた描画を測るゲスト。正解は Windows の出力 (guest/gdipexif.golden)。 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdipexif.h"
IMPORT DWORD WINAPI GdipDrawImage(GPOBJ graphics, GPOBJ image, REAL x, REAL y);
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *graphics);
#define W 32
#define H 24
static DWORD px[H][W];
static GPOBJ canvas, graphics;
static void draw(GPOBJ image) {
    int x, y, x0 = W, x1 = 0, y0 = H, y1 = 0;
    static const char D[] = "0123456789abcdef";
    for (y = 0; y < H; y++) for (x = 0; x < W; x++) px[y][x] = 0xff0000ffu;
    say(" draw="); say_dec(GdipDrawImage(graphics, image, 0x3f800000, 0x3f800000)); gp_flush();
    for (y = 0; y < H; y++) for (x = 0; x < W; x++) if (px[y][x] != 0xff0000ffu) { if (x < x0) x0 = x; if (x + 1 > x1) x1 = x + 1; if (y < y0) y0 = y; if (y + 1 > y1) y1 = y + 1; }
    say(" "); say_dec(x0); say(" "); say_dec(y0); say(" "); say_dec(x1); say(" "); say_dec(y1);
    end_line();
    for (y = y0; y < y1; y++) {
        for (x = x0; x < x1; x++) { char t[8]; int i; for (i = 0; i < 6; i++) t[i] = D[px[y][x] >> (20 - 4 * i) & 15]; t[6] = ' '; t[7] = 0; say(t); }
        end_line();
        gp_flush();
    }
}
IMPORT DWORD WINAPI GdipCreateBitmapFromStream(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipGetImageDimension(GPOBJ image, REAL *w, REAL *h);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *value);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
IMPORT void *WINAPI SHCreateMemStream(const void *data, DWORD size);
static DWORD bits(REAL f) { union { REAL f; DWORD d; } u; u.f = f; return u.d; }
void entry(void) {
    DWORD token, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    GdipCreateBitmapFromScan0(W, H, W * 4, 0x26200a, (PIXEL_BYTE *)px, &canvas);
    GdipGetImageGraphicsContext(canvas, &graphics);
    for (k = 0; k < sizeof heads / sizeof heads[0]; k++) {
        static unsigned char file[1024];
        unsigned n = 2, i;
        file[0] = 0xff; file[1] = 0xd8;
        for (i = 0; i < heads[k].size; i++) file[n++] = heads[k].head[i];
        for (i = 0; i < sizeof tail; i++) file[n++] = tail[i];
        GPOBJ image = NULL;
        void *stream = SHCreateMemStream(file, n);
        REAL w = 0, t = 0;
        DWORD flags = 0, s = GdipCreateBitmapFromStream(stream, &image);
        say(heads[k].name);
        say(" load=");
        say_dec(s);
        if (s == 0) {
            GdipGetImageDimension(image, &w, &t);
            GdipGetImageFlags(image, &flags);
            say(" dim="); say_hex(bits(w)); say(" "); say_hex(bits(t));
            say(" flags="); say_hex(flags);
            draw(image);
            GdipDisposeImage(image);
        }
        end_line();
        gp_flush();
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
