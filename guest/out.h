/* ゲストの標準出力への書き出し。出力には、実行のたびに変わる値 (アドレス、ハンドルの数値、
 * スレッド ID、時刻) を含めない。 */
#ifndef SAKE_GUEST_OUT_H
#define SAKE_GUEST_OUT_H

#include "win.h"

static HANDLE out;

static inline DWORD length(const char *text) {
    DWORD n = 0;
    while (text[n] != 0) {
        n++;
    }
    return n;
}

#ifdef OUT_HELD
/* 時間で変わる振る舞いを測るゲストは、書く時間が測る間に入らないように、終わりの put_held まで溜める。 */
static char held[OUT_HELD];
static DWORD held_used;

static inline void put(const char *text) {
    while (*text != 0 && held_used < OUT_HELD) {
        held[held_used++] = *text++;
    }
}

/* 溜めた出力を書く。 */
static inline void put_held(void) {
    DWORD written = 0;
    WriteFile(out, held, held_used, &written, NULL);
    held_used = 0;
}
#else
static inline void put(const char *text) {
    DWORD written = 0;
    WriteFile(out, text, length(text), &written, NULL);
}
#endif

static inline void put_hex(DWORD value) {
    char digits[11];
    int i;
    digits[0] = '0';
    digits[1] = 'x';
    for (i = 0; i < 8; i++) {
        DWORD nibble = (value >> (28 - 4 * i)) & 0xFu;
        digits[2 + i] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
    }
    digits[10] = 0;
    put(digits);
}

static inline void line(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put("\r\n");
}

#endif
