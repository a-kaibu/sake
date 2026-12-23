/*
 * D3DDisassemble の、命令と引数の文を確かめる: 全部の命令の番号、修飾、引数のレジスタ・要素・番号・符号・精度、即値。
 */
#include "d3dasm.h"

/* 引数の例: 4 要素のレジスタを、書く形と読む形で。 */
static const DWORD PLAIN[] = {0x1000f2, 1, 0x100e46, 2, 0x100e46, 3, 0x100e46, 4, 0x100e46, 5, 0x100e46, 6, 0x100e46, 7};
/* 即値を読む引数の例。 */
static const DWORD LITERAL[] = {0x1000f2, 0, 0x4e46, 0x3f800000, 1, 0xffffffff, 0x7fc00000, 0x4e46, 0, 0x2710, 0x2711, 0xff800000, 0x4001, 7, 0x4001, 8};
/* 頭の語の修飾。 */
static const DWORD CONTROLS[] = {1u << 11, 1u << 12, 1u << 13, 1u << 14, 1u << 18, 5u << 19, 0xfff800};
/* 頭の語の後ろの修飾。 */
static const DWORD EXTRAS[][4] = {
    {0x1e01, 0, 0, 0}, {0x80, 0, 0, 0}, {0xc2, 0, 0, 0}, {0x155543, 0, 0, 0}, {0x80000201, 0x800000c2, 0x155543, 0}, {0x80000201, 0x401, 0, 0}, {0x80008302, 0x44443, 0, 0}, {5, 0, 0, 0},
};
/* 即値の例。 */
static const DWORD VALUES[] = {
    0, 1, 2, 9999, 10000, 10001, 0x7fffff, 0x800000, 0x3dcccccd, 0x3f800000, 0x40490fdb, 0x4b800000, 0x7149f2ca, 0x7f7fffff, 0x7f800000, 0x7f800001, 0x7fc00000, 0x7fffffff,
    0x80000000, 0x80000001, 0x80800000, 0xbf800000, 0xc61c4000, 0xff800000, 0xff800001, 0xffc00000, 0xffffd8f0, 0xffffd8ef, 0xffffffff,
};
/* 倍精度の即値の例。 */
static const DWORD DOUBLES[][2] = {
    {0, 0}, {0, 0x3ff00000}, {0, 0xbff00000}, {0x9999999a, 0x3fb99999}, {0, 0x7ff00000}, {0, 0xfff00000}, {1, 0x7ff00000}, {0, 0x7ff80000}, {0, 0xfff80000}, {0, 0x80000000}, {0xffffffff, 0x3fffffff}, {0x54442d18, 0x400921fb}, {0x1f2cf6c9, 0x54b249ad}, {1, 0},
};

/* 番号 `number` が、名前と引数だけの命令か (宣言・付録の資料・関数の呼び出しでない)。 */
static int ordinary(DWORD number) {
    return !(number == 0x35 || number == 0x78 || (number >= 0x58 && number <= 0x6a) || (number >= 0x71 && number <= 0x74) || (number >= 0x8f && number <= 0xa2) || number == 0xce);
}

static void sweep(const char *name, DWORD first, DWORD last, DWORD control, const DWORD *extras, const DWORD *arguments, DWORD count) {
    DWORD number, i;
    begin(0x50);
    for (number = first; number < last; number++) {
        if (ordinary(number)) {
            DWORD at = used, more = control;
            word(0);
            for (i = 0; extras != NULL && i < 4 && extras[i] != 0; i++) {
                more |= 0x80000000u;
                word(extras[i]);
            }
            for (i = 0; i < count; i++) {
                word(arguments[i]);
            }
            box[at] = number | more | (used - at) << 24;
        }
    }
    show_code(name, 0x40);
}

/* 書き先の後ろに、引数 `words` を持つ mov。 */
static void move(const DWORD *words, DWORD count) {
    DWORD line[12], i;
    line[0] = 0x1000f2;
    line[1] = 0;
    for (i = 0; i < count; i++) {
        line[2 + i] = words[i];
    }
    emit(0x36, line, count + 2);
}

static void operands(DWORD version) {
    DWORD kind, places, i;
    begin(version);
    for (kind = 0; kind < 0x2b; kind++) {
        for (places = 0; places < 4; places++) {
            DWORD words[4] = {0xe46 | kind << 12 | places << 20, 1, 2, 3};
            if (kind != 4 && kind != 5) {
                move(words, places + 1);
            }
        }
    }
    show_code("registers", 0x40);
    begin(version);
    for (i = 0; i < 16; i++) {
        DWORD mask[2] = {0x100002 | i << 4, 1}, swizzle[2] = {0x100006 | (i * 0x11 ^ 0x1b) << 4, 1}, one[2] = {0x10000a | i << 4, 1}, few[2] = {0x100000 | i, 1};
        move(mask, 2);
        move(swizzle, 2);
        move(one, 2);
        if ((i & 3) != 2) {
            move(few, 2);
        }
    }
    for (i = 0; i < 64; i++) {
        /* 符号・精度・揃わない印と、知らない種類の修飾。 */
        DWORD words[3] = {0x80100e46, 1 | (i & 3) << 6 | (i >> 2 & 7) << 14 | (i >> 5) << 17, 1}, other[3] = {0x80100e46, 2 | i << 6, 1}, literal[3] = {0x80004001, 1 | (i & 3) << 6 | (i >> 2 & 7) << 14, 0x40000000};
        move(words, 3);
        if (i < 8) {
            move(other, 3);
        }
        if (i < 32) {
            move(literal, 3);
        }
    }
    for (kind = 0; kind < 4; kind += 3) {
        for (i = 0; i < 4; i++) {
            static const DWORD LOW[4] = {0x001, 0x012, 0xe46, 0x02a};
            DWORD moved[5] = {0x2208e46, 1, 0x100000 | kind << 12 | LOW[i], 3, 0}, added[6] = {0x6208e46, 1, 0xfffffffe, 0x200000 | kind << 12 | LOW[i], 3, 1}, sharp[6] = {0x6208e46, 1, 7, 0x80100000 | kind << 12 | LOW[i], 0x4041, 3};
            moved[0] = 0x4208e46;
            move(moved, 4);
            move(added, 6);
            move(sharp, 6);
        }
    }
    show_code("operands", 0x40);
}

static void literals(DWORD flags) {
    static const DWORD NUMBERS[] = {0x36, 0x00, 0x1e, 0x37};
    DWORD i, k;
    begin(0x50);
    for (k = 0; k < COUNT_OF(NUMBERS); k++) {
        for (i = 0; i < COUNT_OF(VALUES); i++) {
            DWORD words[] = {0x1000f2, 0, 0x4001, VALUES[i], 0x4e46, VALUES[i], 1, VALUES[(i + 1) % COUNT_OF(VALUES)], 0, 0x100e46, 1};
            emit(NUMBERS[k], words, COUNT_OF(words));
        }
    }
    show_code("literals", flags);
    begin(0x50);
    for (i = 0; i < COUNT_OF(DOUBLES); i++) {
        const DWORD *next = DOUBLES[(i + 1) % COUNT_OF(DOUBLES)];
        DWORD words[] = {0x5e46, DOUBLES[i][0], DOUBLES[i][1], next[0], next[1]}, one[] = {0x5001, DOUBLES[i][1]};
        move(words, 5);
        move(one, 2);
    }
    show_code("doubles", flags);
}

static void calls(void) {
    static const DWORD KINDS[] = {0x111000, 0x311000, 0x211000, 0x111e46, 0x100e46, 0x310001};
    DWORD i;
    begin(0x50);
    for (i = 0; i < COUNT_OF(KINDS); i++) {
        DWORD words[] = {4, KINDS[i], 1, 2, 3};
        emit(0x78, words, 5);
    }
    show_code("calls", 0x40);
}


IMPORT const char *WINAPI GetCommandLineA(void);
void entry(void) {
    const char *t = GetCommandLineA(); DWORD i, n = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    while (*t != 0 && *t != ' ') t++;
    while (*t == ' ') t++;
    for (; *t >= '0' && *t <= '9'; t++) n = n * 10 + (DWORD)(*t - '0');
    for (i = n; i < 0x1d8; i++) {
        put("#"); { char d[4]; d[0] = (char)('0' + i / 100); d[1] = (char)('0' + i / 10 % 10); d[2] = (char)('0' + i % 10); d[3] = 0; put(d); } put(" ");
        if (i & 1) sweep("x", i / 2, i / 2 + 1, 0, NULL, LITERAL, COUNT_OF(LITERAL)); else sweep("x", i / 2, i / 2 + 1, 0, NULL, PLAIN, COUNT_OF(PLAIN));
    }
    if (n < 500) { put("#500 "); operands(0x50); put("#501 "); operands(0x51); } if (n < 502) { put("#502 "); literals(0); put("#503 "); literals(0xc0); } if (n < 504) { put("#504 "); calls(); }
    for (i = n < 600 ? 0 : n - 600; i < COUNT_OF(CONTROLS); i++) { put("#60"); { char d[3]; d[0] = (char)('0' + i); d[1] = ' '; d[2] = 0; put(d); } sweep("controls", 0, 0x58, CONTROLS[i], NULL, PLAIN, 8); sweep("controls", 0x6b, 0xec, CONTROLS[i], NULL, PLAIN, 8); }
    ExitProcess(42);
}
