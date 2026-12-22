/* crypt32 の文字列変換のゲスト (guest/cryptenc.c・guest/cryptdec.c) の、宣言と字の書き方。 */
#ifndef SAKE_GUEST_CRYPTROW_H
#define SAKE_GUEST_CRYPTROW_H

#include "row.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI CryptBinaryToStringA(const unsigned char *data, DWORD size, DWORD flags, char *text, DWORD *count);
IMPORT BOOL WINAPI CryptBinaryToStringW(const unsigned char *data, DWORD size, DWORD flags, WCHAR *text, DWORD *count);

#define NOCRLF 0x40000000u
#define NOCR 0x80000000u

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


/* 決まった中身のバイト: 0x00 から 0x07 刻みで、見えない字も見える字も入る。 */
static unsigned char data[64];

static inline void fill_data(void) {
    DWORD i;
    for (i = 0; i < sizeof(data); i++) {
        data[i] = (unsigned char)(i * 7u + 1u);
    }
}

#endif
