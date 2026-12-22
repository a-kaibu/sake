/*
 * 大きい書体の字の形を測るゲスト (meiryow.c・bigfont.c) に共通の、256×256 の 8 ビットの DIB への一文字ずつの描画と要約。
 */
#ifndef SAKE_BIGFONT_H
#define SAKE_BIGFONT_H

#include "widefont.h"

#define BIG_WIDTH 256
#define BIG_HEIGHT 256

/* `BIG_WIDTH`×`BIG_HEIGHT` の DIB の全ての語の FNV-1a。八つずつ書き下して、sake で動かす命令の数を抑える。 */
static DWORD big_hash(void) {
    const DWORD *word = (const DWORD *)pixels;
    const DWORD *end = word + BIG_WIDTH * BIG_HEIGHT / 4;
    DWORD hash = 0x811C9DC5u;
    while (word != end) {
        hash = (hash ^ word[0]) * 0x01000193u;
        hash = (hash ^ word[1]) * 0x01000193u;
        hash = (hash ^ word[2]) * 0x01000193u;
        hash = (hash ^ word[3]) * 0x01000193u;
        hash = (hash ^ word[4]) * 0x01000193u;
        hash = (hash ^ word[5]) * 0x01000193u;
        hash = (hash ^ word[6]) * 0x01000193u;
        hash = (hash ^ word[7]) * 0x01000193u;
        word += 8;
    }
    return hash;
}

/* `BIG_WIDTH`×`BIG_HEIGHT` の DIB の画素を 0 にする。 */
static void big_clear(void) {
    DWORD *word = (DWORD *)pixels;
    DWORD *end = word + BIG_WIDTH * BIG_HEIGHT / 4;
    while (word != end) {
        word[0] = 0;
        word[1] = 0;
        word[2] = 0;
        word[3] = 0;
        word[4] = 0;
        word[5] = 0;
        word[6] = 0;
        word[7] = 0;
        word += 8;
    }
}

/* 書体 `font` の寸法と、文字 `units` (NUL まで) を一つずつ (32, 8) に描いた DIB の要約と、ABC の幅と文字の寸法。 */
static void big_font(const char *name, HDC dc, HGDIOBJ font, const WCHAR *units) {
    put("font.");
    put(name);
    put("\r\n");
    line("made", font != NULL);
    SelectObject(dc, font);
    outline_metrics(dc);
    for (; *units != 0; units++) {
        put_hex(*units);
        measure(dc, "", *units);
        big_clear();
        SetLastError(MARK);
        line("  drawn", (DWORD)TextOutW(dc, 32, 8, units, 1));
        line("  error", GetLastError());
        GdiFlush();
        line("  pixels", big_hash());
    }
}

#endif
