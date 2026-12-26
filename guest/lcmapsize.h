/*
 * LCMapStringA (LCMAP_LOWERCASE) と GetStringTypeA の後の最後のエラーと列の長さを問うゲストの共通の部分
 * (guest/lcmapsize.c・guest/lcmapshort.c・guest/lcmapwest.c・
 * guest/lcmappair.c・guest/lcmappairshort.c)。LCMapStringA は短い列では最後のエラーを変えず、長い列では
 * 0 にする。長さを 1 から順に問い、最後のエラーか答えの変わる長さを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#ifndef SAKE_LCMAPSIZE_H
#define SAKE_LCMAPSIZE_H

#include "out.h"

typedef unsigned short WORD;
typedef unsigned char BYTE;

IMPORT BOOL WINAPI GetStringTypeA(DWORD locale, DWORD type, const BYTE *text, int len, WORD *types);
IMPORT int WINAPI LCMapStringA(DWORD locale, DWORD flags, const BYTE *text, int len, BYTE *dest, int size);

#define MARK 1234u
#define LCMAP_LOWERCASE 0x0100u
#define MOST 4200

static BYTE single[MOST + 1];
static BYTE pairs[MOST + 1];
static BYTE dest[2 * MOST];
static WORD types[MOST + 1];

/* 長さ 1 から MOST まで問い、答えの差か最後のエラーが前の長さと違う所を書く。 */
static void sweep(const char *name, DWORD locale, const BYTE *text, int step, int kind) {
    DWORD last_error = 0xFFFFFFFFu;
    int last_difference = 0x7FFFFFFF;
    int len;
    for (len = step; len <= MOST; len += step) {
        int got;
        DWORD error;
        SetLastError(MARK);
        if (kind == 0) {
            got = LCMapStringA(locale, LCMAP_LOWERCASE, text, len, dest, sizeof(dest)) - len;
        } else if (kind == 1) {
            got = LCMapStringA(locale, LCMAP_LOWERCASE, text, len, NULL, 0) - len;
        } else if (kind == 2) {
            got = LCMapStringA(locale, LCMAP_LOWERCASE, text, len, dest, len) - len;
        } else if (kind == 3) {
            got = len == 1 ? 0 : LCMapStringA(locale, LCMAP_LOWERCASE, text, len, dest, len - 1);
        } else {
            got = GetStringTypeA(locale, 1, text, len, types);
        }
        error = GetLastError();
        if (error != last_error || got != last_difference) {
            put(name);
            put(" len=");
            put_hex((DWORD)len);
            put(" got=");
            put_hex((DWORD)got);
            put(" error=");
            put_hex(error);
            put("\r\n");
            last_error = error;
            last_difference = got;
        }
    }
}

/* 一バイトの文字だけの列と、二バイトの文字だけの列を作る。 */
static void fill(void) {
    int i;
    for (i = 0; i < MOST; i++) {
        single[i] = 'A';
        pairs[i] = (i & 1) ? 0x60u : 0x82u;
    }
}

#endif
