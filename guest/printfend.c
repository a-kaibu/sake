/*
 * user32 の書式 (wsprintfA・wsprintfW) の、出力の上限の境目・%p・64 ビットの整数・文字種の大きさの縦断シナリオ
 * (整数の印・幅・精度の全ての組は guest/printfint.c)。
 *
 * - edge.*: 長さ 1016 から 1024 の文字列の後ろに書式を一つ置き、1024 文字の上限の前後の出力をそのまま見る。
 *   "~" は書かれていない所、"<0>" は 0。
 * - pointer.*・long.*: %p と %I64 の幅・精度・印。二つ目の引数を続けて読んで、読んだ語の数を確かめる。
 * - unit.*・text.*: 文字と文字列の文字種 (h l w t と大文字)。文字列は 0x20000000 の 41 00 42 00 00 00 (A 版の文字列なら "A"、
 *   W 版の文字列なら "AB")。
 * - wrap.*: 32 ビットに収まらない幅と精度。
 */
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

#define ALL(list) list, (int)(sizeof(list) / sizeof(list[0]))

void entry(void) {
    static const char *const pointer[] = {"%p|%x", "%12p", "%-12p", "%012p", "%#p", "%#12p", "%.3p", "%.10p", "%12.10p", "%hp", "%lp", "%wp", "%I64p|%x"};
    static const char *const wide_int[] = {"%I64d|%x", "%I64i", "%I64u", "%I64x", "%I64X", "%#I64x", "%22I64d", "%022I64d", "%-22I64x", "%.20I64d", "%I32d|%x", "%I32x", "%I6d", "%I3d", "%I46d", "%I65d", "%I64", "%I64h", "%I6", "%I", "%wd", "%td", "%wx", "%tx", "%hI64d", "%I64hd", "%lI64d"};
    static const char *const units[] = {"%c", "%hc", "%lc", "%wc", "%tc", "%C", "%hC", "%lC", "%wC", "%tC", "%Ic", "%I64c|%x", "%.c", "%5.0c", "%5.3c", "%05.3c", "%-05c", "%#c"};
    static const char *const text[] = {"%s", "%hs", "%ls", "%ws", "%ts", "%S", "%hS", "%lS", "%wS", "%tS", "%Is", "%I64s|%x", "%5hs", "%5ls", "%.1hs", "%.1ls", "%05.3s", "%05.s", "%-05s", "%-5.1s", "%5.1ls", "%#05s"};
    static const char *const wrap[] = {"%4294967301d", "%4294967295d", "%2147483648d", "%.4294967299d", "%.4294967295d", "%.2147483648d", "%-4294967301d", "%04294967301d"};
    static const char *const wrap_text[] = {"%4294967301hs", "%4294967295hs", "%.4294967296hs", "%.4294967295hs", "%.2147483648hs"};
    char *fixed;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    fixed = (char *)VirtualAlloc((void *)0x20000000, 4096, 0x3000, 4);
    line("fixed", (DWORD)fixed);
    if (fixed != (char *)0x20000000) {
        ExitProcess(1);
    }
    fixed[0] = 'A';
    fixed[2] = 'B';
    for (i = 0; i < 1199; i++) {
        lead[i] = (char)('a' + i % 26);
        wide_lead[i] = (unsigned char)lead[i];
    }
    edge("%s%d", 789, 0);
    edge("%s%d", 0xFFFFFCEBu, 0);
    edge("%s%7d", 0xFFFFFCEBu, 0);
    edge("%s%-7d", 0xFFFFFCEBu, 0);
    edge("%s%07d", 0xFFFFFCEBu, 0);
    edge("%s%.5d", 0xFFFFFCEBu, 0);
    edge("%s%6.4d", 0xFFFFFCEBu, 0);
    edge("%s%#x", 0x1a2b, 0);
    edge("%s%#6X", 0x1a2b, 0);
    edge("%s%-6x", 0x1a2b, 0);
    edge("%s%I64d", 0x89ABCDEFu, 0xFFFFFFFEu);
    edge("%s%p", 0x1a2b, 0);
    edge("%s%c", 'Z', 0);
    edge("%s%4c", 'Z', 0);
    edge("%s%-4c", 'Z', 0);
    edge("%s%hs", 0x20000000u, 0);
    edge("%s%ls", 0x20000000u, 0);
    edge("%s%5ls", 0x20000000u, 0);
    edge("%s%-5ls", 0x20000000u, 0);
    edge("%sxyz", 0, 0);
    edge("%s%%%d", 5, 0);
    row("pointer", ALL(pointer), 0x1a2b, 0x33, 0x44);
    row("pointer.high", ALL(pointer), 0x89ABCDEFu, 0x33, 0x44);
    row("pointer.zero", ALL(pointer), 0, 0, 0x44);
    row("long", ALL(wide_int), 0x89ABCDEFu, 0xFFFFFFFEu, 0x44);
    row("long.positive", ALL(wide_int), 0x89ABCDEFu, 0x12, 0x44);
    row("long.zero", ALL(wide_int), 0, 0, 0x44);
    row("long.minimum", ALL(wide_int), 0, 0x80000000u, 0x44);
    row("unit", ALL(units), 'Z', 0x33, 0x44);
    row("unit.141", ALL(units), 0x141, 0x33, 0x44);
    row("unit.high", ALL(units), 0x5A0041u, 0x33, 0x44);
    row("unit.zero", ALL(units), 0, 0x33, 0x44);
    row("text", ALL(text), 0x20000000u, 0x33, 0x44);
    row("wrap", ALL(wrap), 42, 0x33, 0x44);
    row("wrap", ALL(wrap_text), 0x20000000u, 0x33, 0x44);
    put("printfend: end\r\n");
    ExitProcess(42);
}
