/*
 * 太いペンとブラシで描く図形の、混ぜ方 (SetROP2) ごとの絵。
 *
 * 「blend.ビット.ブラシ.混ぜ方.図形=値」。ブラシは 0 が無地、1 が中空。値は絵の画素をまとめた FNV-1a の値。
 */
#include "widen.h"

static void blended(HDC dc, LONG bits, LONG hollow, LONG mode) {
    static const LONG kinds[] = {0, 1, 2, 3, 7, 20};
    int i, at;
    for (i = 0; i < 6; i++) {
        SetROP2(dc, 13);
        clean(dc);
        SetROP2(dc, (int)mode);
        if (kinds[i] == 20) {
            BeginPath(dc);
            special(dc, 18);
            EndPath(dc);
            StrokeAndFillPath(dc);
        } else {
            shape(dc, kinds[i]);
        }
        GdiFlush();
        mixed = 2166136261u;
        for (at = 0; at < 48 * 48 * bits / 32; at++) {
            mix((LONG)pixels[at]);
        }
        name("blend", bits, hollow, mode);
        ch('.');
        num(kinds[i]);
        ch('=');
        num((LONG)mixed);
        flush();
    }
}

void entry(void) {
    LONG bits, hollow, mode;
    out = GetStdHandle((DWORD)-11);
    for (bits = 32; bits > 0; bits -= 16) {
        HDC dc = canvas((WORD)bits);
        SelectObject(dc, geometric(0x2200, 6));
        for (hollow = 0; hollow < 2; hollow++) {
            SelectObject(dc, hollow ? GetStockObject(NULL_BRUSH) : CreateSolidBrush(0x20A050));
            for (mode = 1; mode <= 16; mode++) {
                blended(dc, bits, hollow, mode);
            }
        }
    }
    ExitProcess(42);
}
