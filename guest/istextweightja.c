/*
 * IsTextUnicode の統計の重み。資源 (istextweightja.rc) で ANSI コードページを日本語 (932) にする。ほかの判定は
 * guest/istextunicode.c。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned int UINT;

IMPORT BOOL WINAPI IsTextUnicode(const void *buffer, int size, int *tests);
IMPORT UINT WINAPI GetACP(void);

static WCHAR text[700];

/* 全部の試験を頼んだときの印。 */
static DWORD ask(const void *buffer, int size) {
    int tests = -1;
    IsTextUnicode(buffer, size, &tests);
    return (DWORD)tests;
}

/* 932 の先頭のバイトがあるときの統計の重み。先頭のバイトを持つ文字を `k` 個、他を `n - k` 個並べ、上下のバイトの差の和の
 * 比が約 1.5・2.5・3.5 の三つの列の答えを一桁ずつに詰める。 */
static DWORD weighed(DWORD n, DWORD k, int at_end, int odd) {
    static const unsigned char RATIO[] = {87, 52, 37};
    DWORD r, i, code = 0;
    for (r = 0; r < 3; r++) {
        for (i = 0; i < n; i++) {
            int leads = at_end ? i >= n - k : i < k;
            unsigned char fixed = leads ? 0x81 : 0x7F;
            text[i] = (WCHAR)(odd ? (fixed << 8) | RATIO[r] : (RATIO[r] << 8) | fixed);
        }
        code |= ((ask(text, (int)(n * 2)) >> (odd ? 5 : 1)) & 1) << (r * 4);
    }
    return code;
}

static void weights(void) {
    static const DWORD LENGTHS[] = {48, 64, 96, 128, 160, 200, 255, 256, 300};
    DWORD index, n, k;
    put("weights:\r\n");
    for (index = 0; index < 40 + sizeof(LENGTHS) / sizeof(LENGTHS[0]); index++) {
        n = index < 40 ? index + 1 : LENGTHS[index - 40];
        for (k = 1; k <= n; k = k < 12 ? k + 1 : k + n / 8 + 1) {
            put_hex(n);
            put(" ");
            put_hex(k);
            put(" ");
            put_hex(weighed(n, k, 0, 0));
            put(" ");
            put_hex(weighed(n, k, 1, 0));
            put(" ");
            put_hex(weighed(n, k, 0, 1));
            put("\r\n");
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("acp", GetACP());
    weights();
    put("finished\r\n");
    ExitProcess(42);
}
