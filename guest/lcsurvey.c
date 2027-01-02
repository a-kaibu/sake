/*
 * 日本語 (日本) と不変の地域で LCMapStringW(LCMAP_SORTKEY) の一文字のキーが違う字の範囲を書くゲスト。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const WCHAR *from, int count, WCHAR *to, int size);

#define LCMAP_SORTKEY 0x00000400u

static int same(DWORD first, DWORD second, WCHAR one) {
    unsigned char a[64], b[64];
    int i, n, m;
    n = LCMapStringW(first, LCMAP_SORTKEY, &one, 1, (WCHAR *)a, sizeof a);
    m = LCMapStringW(second, LCMAP_SORTKEY, &one, 1, (WCHAR *)b, sizeof b);
    for (i = 0; i < n && n == m; i++) {
        if (a[i] != b[i]) {
            return 0;
        }
    }
    return n == m;
}

void entry(void) {
    DWORD c, start = 0, runs = 0;
    int inside = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcsurvey: start\r\n");
    for (c = 0xF900; c <= 0x10000; c++) {
        int differs = c < 0x10000 && !same(0x0411, 0x007F, (WCHAR)c);
        if (differs && !inside) {
            start = c;
        }
        if (!differs && inside && runs++ < 600) {
            put_hex(start);
            put("-");
            put_hex(c - 1);
            put("\r\n");
        }
        inside = differs;
    }
    line("runs", runs);
    put("lcsurvey: end\r\n");
    ExitProcess(42);
}
