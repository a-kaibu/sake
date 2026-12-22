/*
 * LCMapStringA (LCMAP_LOWERCASE) の後の最後のエラーと列の長さを問うゲスト。LCMapStringA は短い列では最後のエラーを
 * 変えず、長い列では 0 にする。一バイトの文字だけの列と二バイトの文字だけの列、数だけを問う形、入れ物が足りない形、
 * GetStringTypeA で、最後のエラーの変わる長さを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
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

void entry(void) {
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcmapsize: start\r\n");
    for (i = 0; i < MOST; i++) {
        single[i] = 'A';
        pairs[i] = (i & 1) ? 0x60u : 0x82u;
    }
    sweep("single.room", 0x0411u, single, 1, 0);
    sweep("single.count", 0x0411u, single, 1, 1);
    sweep("single.exact", 0x0411u, single, 1, 2);
    sweep("single.short", 0x0411u, single, 1, 3);
    sweep("single.types", 0x0411u, single, 1, 4);
    sweep("pairs.room", 0x0411u, pairs, 2, 0);
    sweep("pairs.count", 0x0411u, pairs, 2, 1);
    sweep("pairs.exact", 0x0411u, pairs, 2, 2);
    sweep("pairs.short", 0x0411u, pairs, 2, 3);
    sweep("pairs.types", 0x0411u, pairs, 2, 4);
    sweep("western.room", 0x0409u, single, 1, 0);
    sweep("western.exact", 0x0409u, single, 1, 2);
    put("lcmapsize: end\r\n");
    ExitProcess(42);
}
