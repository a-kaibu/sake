/*
 * 16 ビットの色の絵への、画素ごとに不透明度の違う絵の筆での塗りの格子。
 *
 * GDI+ は 5 ビットと 6 ビットの色へ誤差を散らして書く。散らす位相が、描く先の原点と、続く画素の不透明さの並びとで決まるので、
 * 並びを疑似乱数にした絵の筆で塗った後の画素を書く。
 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdippaint.h"

IMPORT DWORD WINAPI GdipCreateTexture(GPOBJ image, int wrap, GPOBJ *made);

#define WIDE 14
#define HIGH 4

/* 画素の不透明さを `odds` で選んだ絵の筆。 */
static GPOBJ patterned(DWORD odds, DWORD *cells) {
    GPOBJ image = new_bitmap(WIDE, HIGH, ARGB), brush = NULL;
    int x, y;
    DWORD kind = 0;
    for (y = 0; y < HIGH; y++) {
        for (x = 0; x < WIDE; x++) {
            DWORD color = (next_random() << 8 & 0xffff00) ^ (next_random() & 0xffffff);
            if (next_random() % 8u < odds) {
                kind = next_random() % 3u;
            }
            color |= kind == 0 ? 0 : kind == 1 ? 0xff000000u : (next_random() % 254u + 1u) << 24;
            cells[y * WIDE + x] = color;
            GdipBitmapSetPixel(image, x, y, color);
        }
    }
    GdipCreateTexture(image, 0, &brush);
    GdipDisposeImage(image);
    return brush;
}

void entry(void) {
    static const DWORD FORMS[2] = {0x00021005, 0x00021006};
    static DWORD cells[WIDE * HIGH];
    DWORD token;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (i = 0; i < 160; i++) {
        GPOBJ brush;
        int left = i % 5, right = WIDE - i / 5 % 4, quality = i & 1 ? 2 : 0;
        DWORD form = FORMS[i >> 1 & 1];
        gp_seed = (DWORD)i * 977u;
        bits_shift = i >> 2 & 4;
        brush = patterned((DWORD)(i % 7 + 2), cells);
        open_canvas(form, WIDE, HIGH, 0xff);
        GdipSetCompositingQuality(painter, quality);
        GdipSetRenderingOrigin(painter, i >> 3 & 3, i >> 5);
        say("dither ");
        say_dec((DWORD)i);
        say("=");
        say_status(GdipFillRectangleI(painter, brush, left, 0, right - left, HIGH));
        say_canvas(0, 1);
        close_canvas();
        GdipDeleteBrush(brush);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
