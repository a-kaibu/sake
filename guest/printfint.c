/*
 * user32 の書式 (wsprintfA・wsprintfW・wvsprintfA) の、整数の精度と印の組・大きさ・知らない文字・出力の上限の縦断シナリオ。
 * 体験版 0b71 は "SynthiaPCM:%.8x" を書く。
 *
 * - grid.*: 印 (- # 0) の 8 通り、種類 (d u x X)、幅 (無し・7)、精度 (無し・"."・".0"・".3"・".9")、値 (0・42・-5) の全ての組。
 *   一つの行に 30 個の答えを並べる。
 * - order.*: 印の順と繰り返し。size.*: 大きさ (h l) と 16 ビットに収まらない値。
 * - char.*: % の後の表示できる文字の全て。引数は決まった番地 0x20000000 の、A 版でも W 版でも "A" と読める文字列。
 * - text.*: 文字列と文字の大きさ・印・精度。end.*: 途中で終わる書式。most.*: 1024 文字を超える出力。
 *
 * どの行も三つの関数で書き、W 版と wvsprintfA が A 版と違えばその答えも書く。書いた数は終わりの 0 の位置と違うときだけ書く。
 */
#include "out.h"

typedef const unsigned short *LPCWSTR;
IMPORT int __cdecl wsprintfA(char *out, const char *format, ...);
IMPORT int __cdecl wsprintfW(unsigned short *out, LPCWSTR format, ...);
IMPORT int WINAPI wvsprintfA(char *out, LPCSTR format, const void *arguments);

#define MARK 1234u
#define ROOM 2048

static char narrow[ROOM];
static char listed[ROOM];
static unsigned short wide[ROOM];
static unsigned short wide_format[256];

static void clear(void) {
    int i;
    for (i = 0; i < ROOM; i++) {
        ((volatile char *)narrow)[i] = '~';
        ((volatile char *)listed)[i] = '~';
        ((volatile unsigned short *)wide)[i] = '~';
    }
}

/* 一つの文字を、表示できなければ 16 進で書く。 */
static void unit(DWORD value) {
    char one[2];
    if (value > 0x20 && value < 0x7F) {
        one[0] = (char)value;
        one[1] = 0;
        put(one);
    } else if (value == 0x20) {
        put("_");
    } else {
        put("<");
        put_hex(value);
        put(">");
    }
}

/* 書いた数 count と終わりの 0 の位置が違えば、数も書く。 */
static void counted(int count, int length) {
    if (count != length) {
        put("{count=");
        put_hex((DWORD)count);
        put("}");
    }
}

static int same_text(const char *left, const char *right) {
    int i;
    for (i = 0; left[i] != 0 && left[i] == right[i]; i++) {
    }
    return left[i] == right[i];
}

/* format を三つの関数で書き、答えを一つ書く。 */
static void one(const char *format, DWORD a, DWORD b, DWORD c) {
    DWORD arguments[3];
    int counts[3];
    DWORD errors[3];
    int i;
    int same;
    arguments[0] = a;
    arguments[1] = b;
    arguments[2] = c;
    for (i = 0; format[i] != 0; i++) {
        wide_format[i] = (unsigned char)format[i];
    }
    wide_format[i] = 0;
    for (i = 0; i < 64; i++) {
        ((volatile char *)narrow)[i] = '~';
        ((volatile char *)listed)[i] = '~';
        ((volatile unsigned short *)wide)[i] = '~';
    }
    SetLastError(MARK);
    counts[0] = wsprintfA(narrow, format, a, b, c);
    errors[0] = GetLastError();
    SetLastError(MARK);
    counts[1] = wsprintfW(wide, wide_format, a, b, c);
    errors[1] = GetLastError();
    SetLastError(MARK);
    counts[2] = wvsprintfA(listed, format, arguments);
    errors[2] = GetLastError();
    put(" [");
    for (i = 0; narrow[i] != 0; i++) {
        unit((unsigned char)narrow[i]);
    }
    counted(counts[0], i);
    put("]");
    same = counts[0] == counts[1];
    for (i = 0; same && i <= counts[0]; i++) {
        same = (unsigned char)narrow[i] == wide[i];
    }
    if (!same) {
        put("W[");
        for (i = 0; wide[i] != 0; i++) {
            unit(wide[i]);
        }
        counted(counts[1], i);
        put("]");
    }
    if (counts[2] != counts[0] || !same_text(narrow, listed)) {
        put("V[");
        for (i = 0; listed[i] != 0; i++) {
            unit((unsigned char)listed[i]);
        }
        counted(counts[2], i);
        put("]");
    }
    for (i = 0; i < 3; i++) {
        if (errors[i] != MARK) {
            put("error=");
            put_hex(errors[i]);
        }
    }
}

static int append(char *to, int at, const char *text) {
    int i;
    for (i = 0; text[i] != 0; i++) {
        to[at + i] = text[i];
    }
    to[at + i] = 0;
    return at + i;
}

static void grid(void) {
    static const char *const flags[] = {"", "-", "#", "0", "-#", "-0", "#0", "-#0"};
    static const char *const kinds[] = {"d", "u", "x", "X"};
    static const char *const widths[] = {"", "7"};
    static const char *const precisions[] = {"", ".", ".0", ".3", ".9"};
    static const DWORD values[] = {0, 42, 0xFFFFFFFBu};
    char format[32];
    int f, k, w, p, v, at;
    for (f = 0; f < 8; f++) {
        for (k = 0; k < 4; k++) {
            put("grid.");
            put(flags[f]);
            put(kinds[k]);
            for (w = 0; w < 2; w++) {
                for (p = 0; p < 5; p++) {
                    at = append(format, 0, "%");
                    at = append(format, at, flags[f]);
                    at = append(format, at, widths[w]);
                    at = append(format, at, precisions[p]);
                    append(format, at, kinds[k]);
                    for (v = 0; v < 3; v++) {
                        one(format, values[v], 0, 0);
                    }
                }
            }
            put("\r\n");
        }
    }
}

/* 書式 formats のそれぞれを、値 a b c で書く。 */
static void row(const char *name, const char *const *formats, int count, DWORD a, DWORD b, DWORD c) {
    int i;
    for (i = 0; i < count; i++) {
        put(name);
        put(".");
        put(formats[i]);
        one(formats[i], a, b, c);
        put("\r\n");
    }
}

/* 長さ length の文字列 text を format で書いた、数・終わりの 0 の位置・その後ろが変わらないか。 */
static void most(const char *name, const char *format, const char *text, DWORD other) {
    int count;
    int at;
    clear();
    count = wsprintfA(narrow, format, text, other);
    for (at = 0; at < ROOM && narrow[at] != 0; at++) {
    }
    put(name);
    put(" count=");
    put_hex((DWORD)count);
    put(" end=");
    put_hex((DWORD)at);
    put(" last=");
    unit(at > 0 && at < ROOM ? (unsigned char)narrow[at - 1] : 0);
    put(" kept=");
    put_hex(at + 1 < ROOM && narrow[at + 1] == '~');
    put("\r\n");
}

#define ALL(list) list, (int)(sizeof(list) / sizeof(list[0]))

static char long_text[1200];

void entry(void) {
    static const char *const order[] = {"%0-7d", "%-07d", "%0#7x", "%#07x", "%#-7x", "%--7d", "%##7x", "%00007d", "%-0-7d", "%0-#7x", "%7-d", "%7#x", "%+7d", "% 7d", "%-+7d", "%.-3d", "%.03d", "%.+3d", "%7.3.5d", "%*d", "%.*d", "%i", "%.3i", "%07.3i"};
    static const char *const size[] = {"%hd", "%hi", "%hu", "%hx", "%hX", "%#hx", "%08hx", "%.8hx", "%08hd", "%ld", "%lu", "%lx", "%.8lx", "%#lX", "%hhd", "%lld", "%hld", "%lhd", "%Id", "%I32d", "%I64d", "%I64x", "%I64u", "%Ix"};
    static const char *const text[] = {"%s", "%5s", "%-5s", "%05s", "%#5s", "%.0s", "%.s", "%.3s", "%5.0s", "%hs", "%ls", "%ws", "%S", "%hS", "%lS", "%c", "%5c", "%-5c", "%05c", "%.0c", "%.3c", "%hc", "%lc", "%wc", "%C", "%hC", "%lC"};
    static const char *const end[] = {"%", "a%", "%5", "%-", "%.", "%.3", "%l", "%h", "%05.3l", "%%", "%5%", "%l%"};
    char name[8];
    char *fixed;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    fixed = (char *)VirtualAlloc((void *)0x20000000, 4096, 0x3000, 4);
    line("fixed", (DWORD)fixed);
    if (fixed != (char *)0x20000000) {
        ExitProcess(1);
    }
    fixed[0] = 'A';
    grid();
    row("order", ALL(order), 42, 9, 8);
    row("order.negative", ALL(order), 0xFFFFFFFBu, 9, 8);
    row("size", ALL(size), 0x12345u, 1, 2);
    row("size.high", ALL(size), 0x0001FFFEu, 1, 2);
    row("size.sign", ALL(size), 0x8000u, 1, 2);
    row("size.minimum", ALL(size), 0x80000000u, 1, 2);
    name[0] = '%';
    name[2] = '!';
    name[3] = 0;
    for (i = 0x20; i < 0x7F; i++) {
        name[1] = (char)i;
        put("char.");
        put_hex((DWORD)i);
        one(name, 0x20000000u, 7, 8);
        put("\r\n");
    }
    row("text", ALL(text), 0x20000000u, 7, 8);
    row("text.null", ALL(text), 0, 7, 8);
    row("end", ALL(end), 0x20000000u, 7, 8);
    for (i = 0; i < 1199; i++) {
        long_text[i] = (char)('a' + i % 26);
    }
    most("most.1199", "%s", long_text, 0);
    most("most.1024", "%s", long_text + 175, 0);
    most("most.1023", "%s", long_text + 176, 0);
    most("most.1025", "%s", long_text + 174, 0);
    most("most.after", "%s%d", long_text + 176, 789);
    most("most.width", "%.1s%1100d", long_text, 789);
    most("most.left", "%.1s%-1100d", long_text, 789);
    most("most.precision", "%.1s%.1100d", long_text, 789);
    most("most.plain", long_text, long_text, 0);
    put("printfint: end\r\n");
    ExitProcess(42);
}
