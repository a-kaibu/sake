/* crypt32 の文字列変換のゲスト (guest/cryptenc.c・guest/cryptdec.c) の、宣言と出力の一行。 */
#ifndef SAKE_GUEST_CRYPTROW_H
#define SAKE_GUEST_CRYPTROW_H

#include "out.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI CryptBinaryToStringA(const unsigned char *data, DWORD size, DWORD flags, char *text, DWORD *count);
IMPORT BOOL WINAPI CryptBinaryToStringW(const unsigned char *data, DWORD size, DWORD flags, WCHAR *text, DWORD *count);

#define MARK 1234u
#define NOCRLF 0x40000000u
#define NOCR 0x80000000u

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

/* 字の一つ。CR は `<`、LF は `>`、タブは `^`、空白は `_`、0 は `~`、他の見えない字と印に使う字は `%<16 進 2 桁>`。 */
static inline void add_unit(unsigned char unit) {
    switch (unit) {
    case '\r': add('<'); return;
    case '\n': add('>'); return;
    case '\t': add('^'); return;
    case ' ': add('_'); return;
    case 0: add('~'); return;
    default: break;
    }
    if (unit < 0x21 || unit > 0x7E || unit == '<' || unit == '>' || unit == '^' || unit == '_' || unit == '~' || unit == '%') {
        add('%');
        add_hex(unit, 2);
    } else {
        add((char)unit);
    }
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

/* 決まった中身のバイト: 0x00 から 0x07 刻みで、見えない字も見える字も入る。 */
static unsigned char data[64];

static inline void fill_data(void) {
    DWORD i;
    for (i = 0; i < sizeof(data); i++) {
        data[i] = (unsigned char)(i * 7u + 1u);
    }
}

#endif
