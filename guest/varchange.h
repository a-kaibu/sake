/* oleaut32 の VariantChangeType の、一つの元から全ての種類への答えを書く一行。 */
#ifndef SAKE_GUEST_VARCHANGE_H
#define SAKE_GUEST_VARCHANGE_H

#include "variant.h"

IMPORT HRESULT WINAPI VariantChangeType(VARIANT *to, const VARIANT *from, unsigned short flags, VARTYPE type);
IMPORT HRESULT WINAPI VariantChangeTypeEx(VARIANT *to, const VARIANT *from, DWORD locale, unsigned short flags, VARTYPE type);

/* 米国の英語。 */
#define ENGLISH 0x409u

/* 種類ごとの答えの値。失敗は答えの番号。 */
static inline void add_changed(HRESULT got, VARIANT *to, DWORD error) {
    if (got != 0) {
        add('#');
        add_number((DWORD)got);
        if (to->type != 0) {
            add('t');
            add_number(to->type);
        }
        add_error(error);
        return;
    }
    switch (to->type) {
    case 0:
    case 1:
        add('-');
        break;
    case VT_BSTR: {
        const WCHAR *text = (const WCHAR *)to->data[0];
        DWORD i;
        add('"');
        for (i = 0; i < ((const DWORD *)text)[-1] / 2; i++) {
            if (text[i] >= 0x20 && text[i] < 0x7F && text[i] != '"') {
                add((char)text[i]);
            } else {
                add('{');
                add_number(text[i]);
                add('}');
            }
        }
        add('"');
        break;
    }
    case 14:
        /* DECIMAL: 桁の数と符号、上の 32 ビット、中と下。 */
        add_number(to->spare[0]);
        add(':');
        add_number(*(const DWORD *)&to->spare[1]);
        add(':');
        add_number(to->data[1]);
        add(':');
        add_number(to->data[0]);
        break;
    case 5:
    case 6:
    case 7:
    case 20:
    case 21:
        add_number(to->data[1]);
        add(':');
        add_hex(to->data[0], 8);
        break;
    case 2:
    case 11:
    case 18:
        add_number(to->data[0] & 0xFFFFu);
        break;
    case 16:
    case 17:
        add_number(to->data[0] & 0xFFu);
        break;
    default:
        add_number(to->data[0]);
        break;
    }
    add_error(error);
    VariantClear(to);
}

/* 元 `from` を種類 `type` にした、ロケール `locale` での答え。 */
static inline void changed_in(DWORD locale, const VARIANT *from, unsigned short flags, DWORD type) {
    VARIANT to;
    HRESULT got;
    VariantInit(&to);
    SetLastError(MARK);
    got = VariantChangeTypeEx(&to, from, locale, flags, (VARTYPE)type);
    add(' ');
    add_number(type);
    add('=');
    add_changed(got, &to, GetLastError());
}

/* 元 `from` を種類 `type` にした、英語での答え。 */
static inline void changed(const VARIANT *from, unsigned short flags, DWORD type) {
    changed_in(ENGLISH, from, flags, type);
}

/* 文字列の行の見出し。空白は `_`、他の文字は `{番号}`。 */
static inline void add_units(const WCHAR *units, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        if (units[i] == ' ') {
            add('_');
        } else if (units[i] > 0x20 && units[i] < 0x7F) {
            add((char)units[i]);
        } else {
            add('{');
            add_number(units[i]);
            add('}');
        }
    }
    add_text(" :");
}

/* 文字列と日時を除く、値になる全ての種類。 */
static inline void number_changed(const VARIANT *from, unsigned short flags) {
    static const unsigned char TYPES[] = {2, 3, 4, 5, 6, 11, 14, 16, 17, 18, 19, 20, 21};
    DWORD i;
    for (i = 0; i < sizeof TYPES; i++) {
        changed(from, flags, TYPES[i]);
    }
}

/* 値になる全ての種類。 */
static inline void all_changed(const VARIANT *from, unsigned short flags) {
    static const unsigned char TYPES[] = {2, 3, 4, 5, 6, 7, 8, 11, 14, 16, 17, 18, 19, 20, 21, 22, 23};
    DWORD i;
    for (i = 0; i < sizeof TYPES; i++) {
        changed(from, flags, TYPES[i]);
    }
}

#endif
