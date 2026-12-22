/* 出力の一行を組み立てて書く。 */
#ifndef SAKE_GUEST_ROW_H
#define SAKE_GUEST_ROW_H

#include "out.h"

/* 呼び出しの前に置く最後のエラー。 */
#define MARK 1234u

/* 出力の一行 (長い行は途中で書き出す)。 */
static char row[1024];
static DWORD filled;

static void flush(void) {
    row[filled] = 0;
    put(row);
    filled = 0;
}

static void add(char unit) {
    if (filled == sizeof(row) - 1) {
        flush();
    }
    row[filled++] = unit;
}

static inline void add_text(const char *text) {
    while (*text != 0) {
        add(*text++);
    }
}

static void add_hex(DWORD value, int digits) {
    while (digits-- > 0) {
        DWORD nibble = (value >> (4 * digits)) & 0xFu;
        add((char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10)));
    }
}

/* 十六進の、先頭の 0 を省いた数。 */
static inline void add_number(DWORD value) {
    int digits = 1;
    while (digits < 8 && (value >> (4 * digits)) != 0) {
        digits++;
    }
    add_hex(value, digits);
}

/* 直前の呼び出しの最後のエラー。1234 のままなら書かない。 */
static inline void add_error(DWORD error) {
    if (error != MARK) {
        add('!');
        add_number(error);
    }
}

static inline void finish(void) {
    add_text("\r\n");
    flush();
}

#endif
