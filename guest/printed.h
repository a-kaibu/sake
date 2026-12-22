/* user32 の書式 (wsprintfA・wsprintfW) を両方で書き、出力をそのまま見せる手順 (guest/printfend.c と guest/printfset.c が使う)。 */
#ifndef SAKE_GUEST_PRINTED_H
#define SAKE_GUEST_PRINTED_H

#include "out.h"

typedef const unsigned short *LPCWSTR;
IMPORT int __cdecl wsprintfA(char *out, const char *format, ...);
IMPORT int __cdecl wsprintfW(unsigned short *out, LPCWSTR format, ...);

#define ROOM 1100

static char narrow[ROOM];
static unsigned short wide[ROOM];
static char lead[1200];
static unsigned short wide_lead[1200];
static unsigned short wide_format[64];

static void clear(void) {
    int i;
    for (i = 0; i < ROOM; i++) {
        ((volatile char *)narrow)[i] = '~';
        ((volatile unsigned short *)wide)[i] = '~';
    }
}

static void widen(const char *format) {
    int i;
    for (i = 0; format[i] != 0; i++) {
        wide_format[i] = (unsigned char)format[i];
    }
    wide_format[i] = 0;
}

/* 一つの文字。空白は "_"、0 は "<0>"、他の表示できない文字は 16 進。 */
static void unit(DWORD value) {
    char one[2];
    if (value > 0x20 && value < 0x7F) {
        one[0] = (char)value;
        one[1] = 0;
        put(one);
    } else if (value == 0x20) {
        put("_");
    } else if (value == 0) {
        put("<0>");
    } else {
        put("<");
        put_hex(value);
        put(">");
    }
}

/* [from, to) の出力をそのまま書く。W 版が A 版と違えば W 版も書く。 */
static void shown(int from, int to, int count, int wide_count) {
    int i;
    int same = count == wide_count;
    put(" count=");
    put_hex((DWORD)count);
    put(" [");
    for (i = from; i < to; i++) {
        unit((unsigned char)narrow[i]);
        same = same && (unsigned char)narrow[i] == wide[i];
    }
    put("]");
    if (!same) {
        put(" W count=");
        put_hex((DWORD)wide_count);
        put(" [");
        for (i = from; i < to; i++) {
            unit(wide[i]);
        }
        put("]");
    }
    put("\r\n");
}

/* 長さ 1016 から 1024 の文字列の後ろに format を置く。先頭の "%s" がその文字列。 */
static void edge(const char *format, DWORD value, DWORD high) {
    int length;
    int count;
    int wide_count;
    widen(format);
    for (length = 1016; length <= 1024; length++) {
        clear();
        count = wsprintfA(narrow, format, lead + 1199 - length, value, high);
        wide_count = wsprintfW(wide, wide_format, wide_lead + 1199 - length, value, high);
        put("edge.");
        put(format);
        put(".");
        put_hex((DWORD)length);
        shown(1014, 1028, count, wide_count);
    }
}

static void one(const char *name, const char *format, DWORD a, DWORD b, DWORD c) {
    int count;
    int wide_count;
    clear();
    widen(format);
    count = wsprintfA(narrow, format, a, b, c);
    wide_count = wsprintfW(wide, wide_format, a, b, c);
    put(name);
    put(".");
    put(format);
    shown(0, 24, count, wide_count);
}

static void row(const char *name, const char *const *formats, int count, DWORD a, DWORD b, DWORD c) {
    int i;
    for (i = 0; i < count; i++) {
        one(name, formats[i], a, b, c);
    }
}

/* 端の文字列 (長さ 1199) を作る。 */
static void leads(void) {
    int i;
    for (i = 0; i < 1199; i++) {
        lead[i] = (char)('a' + i % 26);
        wide_lead[i] = (unsigned char)lead[i];
    }
}

#define ALL(list) list, (int)(sizeof(list) / sizeof(list[0]))

#endif
