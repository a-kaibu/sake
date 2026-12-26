/*
 * CreatePixelShader が受ける命令の形を測る Direct3D 8 のゲスト。版・命令・引数の位置・レジスターの種類ごとに、受ける修飾子と
 * 要素の繰り返しをビットで書き、書く先の修飾と、定数の数と、命令の数の上限も書く。
 */
#include "d3d8scene.h"

#define CODE 64u
#define ENDING 0x0000FFFFu

#define TEMP(n) (0x80000000u | (n))
#define ADDRESS(n) (0xB0000000u | (n))
#define ALL 0x000F0000u
#define INPUT(n) (0x90000000u | (n))
#define CONSTANT(n) (0xA0000000u | (n))
#define PLAIN 0x00E40000u

static DWORD code[CODE];
static DWORD emitted;

static const DWORD operations[][2] = {{1, 1}, {2, 2}, {3, 2}, {4, 3}, {5, 2}, {8, 2}, {18, 3}, {80, 3}, {88, 3}, {9, 2}};

static void put_word(DWORD value) {
    code[emitted++] = value;
}

/* 版 1.`minor` の始め: テクスチャを二つ読み、r0 と r1 を書く。 */
static void begin(DWORD minor) {
    DWORD i;
    emitted = 0;
    put_word(0xFFFF0100u | minor);
    for (i = 0; i < 2; i++) {
        put_word(66);
        if (minor == 4) {
            put_word(TEMP(i) | ALL);
            put_word(ADDRESS(i) | PLAIN);
        } else {
            put_word(ADDRESS(i) | ALL);
        }
    }
    if (minor != 4) {
        for (i = 0; i < 2; i++) {
            put_word(1);
            put_word(TEMP(i) | ALL);
            put_word(INPUT(i) | PLAIN);
        }
    }
}

static DWORD made(void) {
    DWORD handle = 0;
    DWORD hr;
    put_word(ENDING);
    hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&handle);
    if (hr == 0) {
        call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
    }
    return hr == 0;
}

/* 引数の位置 `at` の種類 `kind` のレジスター。他の位置は、一時と入力と定数を一つずつ。 */
static DWORD filler(DWORD minor, DWORD at) {
    return (at == 0 ? (minor == 4 ? INPUT(0) : TEMP(0)) : at == 1 ? INPUT(1) : CONSTANT(0)) | PLAIN;
}

static DWORD chosen(DWORD minor, DWORD kind) {
    return kind == 0 ? TEMP(1) : kind == 1 ? INPUT(0) : kind == 2 ? CONSTANT(1) : (minor == 4 ? TEMP(0) : ADDRESS(0));
}

static void arguments(void) {
    static const DWORD swizzles[] = {0xFF, 0xAA, 0x55, 0x00};
    DWORD minor, op, at, kind, form, i;
    for (minor = 1; minor <= 4; minor++) {
        for (op = 0; op < COUNT(operations); op++) {
            for (at = 0; at < operations[op][1]; at++) {
                DWORD got[5];
                got[0] = minor;
                got[1] = operations[op][0];
                got[2] = at;
                for (kind = 0; kind < 4; kind++) {
                    DWORD accepted = 0;
                    /* ビット 0 から 8 は修飾子、9 から 12 は要素の繰り返し。 */
                    for (form = 0; form < 13; form++) {
                        begin(minor);
                        put_word(operations[op][0]);
                        put_word(TEMP(0) | ALL);
                        for (i = 0; i < operations[op][1]; i++) {
                            if (i == at) {
                                put_word(chosen(minor, kind) | (form < 9 ? PLAIN | (form << 24) : swizzles[form - 9] << 16));
                            } else {
                                put_word(filler(minor, i));
                            }
                        }
                        accepted |= made() << form;
                    }
                    got[3] = kind;
                    got[4] = accepted;
                    d3d_words("argument", 0, got, 5);
                }
            }
        }
    }
}

/* 書く先の書き込みの印と修飾: ビット 0 から 3 は飽和の無い x1・x2・x4・d2、4 から 7 は飽和、8 から 11 は x8・d4・d8・x1 の飽和。 */
static void destinations(void) {
    static const DWORD masks[] = {0x000F0000u, 0x00070000u, 0x00080000u, 0x00010000u, 0x00030000u};
    static const DWORD modifiers[] = {0, 1u << 24, 2u << 24, 0xFu << 24, 1u << 20, 1u << 20 | 1u << 24, 1u << 20 | 2u << 24, 1u << 20 | 0xFu << 24, 3u << 24, 0xEu << 24, 0xDu << 24, 2u << 20};
    DWORD minor, op, mask, form, i;
    for (minor = 1; minor <= 4; minor++) {
        for (op = 0; op < COUNT(operations); op++) {
            DWORD got[2 + COUNT(masks)];
            got[0] = minor;
            got[1] = operations[op][0];
            for (mask = 0; mask < COUNT(masks); mask++) {
                got[2 + mask] = 0;
                for (form = 0; form < COUNT(modifiers); form++) {
                    begin(minor);
                    if (minor == 4) {
                        put_word(1);
                        put_word(TEMP(0) | ALL);
                        put_word(INPUT(0) | PLAIN);
                    }
                    put_word(operations[op][0]);
                    put_word(TEMP(0) | masks[mask] | modifiers[form]);
                    for (i = 0; i < operations[op][1]; i++) {
                        put_word(filler(minor, i));
                    }
                    got[2 + mask] |= made() << form;
                }
            }
            d3d_words("destination", 0, got, 2 + COUNT(masks));
        }
    }
}

/* 一つの命令が読める、違うレジスターの数。 */
static void registers(void) {
    DWORD minor, kind, first, second, third;
    for (minor = 1; minor <= 4; minor++) {
        for (kind = 0; kind < 4; kind++) {
            DWORD got[2];
            got[0] = minor * 16 + kind;
            got[1] = 0;
            for (first = 0; first < 2; first++) {
                for (second = 0; second < 2; second++) {
                    for (third = 0; third < 3; third++) {
                        DWORD numbers[3];
                        DWORD i;
                        numbers[0] = first;
                        numbers[1] = second;
                        numbers[2] = third;
                        begin(minor);
                        put_word(4);
                        put_word(TEMP(0) | ALL);
                        for (i = 0; i < 3; i++) {
                            DWORD number = numbers[i];
                            DWORD from = kind == 0 ? TEMP(number % 2) : kind == 1 ? INPUT(number % 2) : kind == 2 ? CONSTANT(number) : (minor == 4 ? TEMP(number % 2) : ADDRESS(number % 2));
                            put_word(from | PLAIN);
                        }
                        got[1] |= made() << (first * 6 + second * 3 + third);
                    }
                }
            }
            d3d_words("registers", 0, got, 2);
        }
    }
}

/* 命令の数: 演算を `count` 個並べて受ける最大。 */
static void lengths(void) {
    DWORD minor, op, count, i, k;
    for (minor = 1; minor <= 4; minor++) {
        for (op = 0; op < COUNT(operations); op++) {
            DWORD got[3];
            got[0] = minor;
            got[1] = operations[op][0];
            got[2] = 0;
            for (count = 1; count <= 10; count++) {
                begin(minor);
                if (minor == 4) {
                    put_word(1);
                    put_word(TEMP(0) | ALL);
                    put_word(INPUT(0) | PLAIN);
                }
                for (k = 0; k < count; k++) {
                    put_word(operations[op][0]);
                    put_word(TEMP(0) | ALL);
                    for (i = 0; i < operations[op][1]; i++) {
                        put_word(filler(minor, i));
                    }
                }
                got[2] |= made() << count;
            }
            d3d_words("length", 0, got, 3);
        }
    }
}

/* 乱数の場面で拒まれて、上の表で説明の付かないコード。引数か書く先の修飾を一つずつ外した形も受けるかを調べる。 */
static const DWORD left[][32] = {
    {0xFFFF0101u, 0x42u, 0xB00F0000u, 0x42u, 0xB00F0001u, 0x4u, 0x8F1F0000u, 0xA1FF0000u, 0x93FF0001u, 0x94E40000u, 0x3u, 0x821F0001u, 0x84E40000u, 0xA0E40002u, 0x4u, 0x811F0000u, 0x81E40000u, 0x81E40000u, 0xB6FF0001u, 0x2u, 0x801F0000u, 0xA3E40000u, 0x85FF0000u, 0xFFFFu},
    {0xFFFF0101u, 0x42u, 0xB00F0000u, 0x42u, 0xB00F0001u, 0x1u, 0x801F0000u, 0x92E40001u, 0x4u, 0x8F170000u, 0x95E40000u, 0x81FF0000u, 0xA1E40001u, 0xFFFFu},
};

static DWORD accepts(const DWORD *words) {
    DWORD i = 0;
    emitted = 0;
    while (words[i] != ENDING) {
        put_word(words[i++]);
    }
    return made();
}

static void reduced(void) {
    DWORD i;
    for (i = 0; i < COUNT(left); i++) {
        DWORD words[32];
        DWORD k, at;
        for (k = 0; k < 32; k++) {
            words[k] = left[i][k];
        }
        /* 語の位置ごとに、修飾と繰り返しを外す (引数) か、倍率と飽和を外し四要素を書く (書く先)。版の語と tex は変えない。 */
        for (at = 5; words[at] != ENDING; at++) {
            DWORD word = words[at];
            DWORD got[4];
            if ((word & 0x80000000u) == 0) {
                continue;
            }
            got[0] = i;
            got[1] = at;
            got[2] = word;
            words[at] = (word & 0x00FF0000u) == 0x00E40000u || (word & 0x00FF0000u) == 0x00FF0000u ? (word & 0xF0FFFFFFu) : ((word & 0xF00FFFFFu) | ALL);
            got[3] = accepts(words);
            words[at] = word;
            d3d_words("reduced", 0, got, 4);
        }
        /* 後ろの命令を一つずつ削る代わりに、前から何命令までなら受けるか。 */
        {
            DWORD got[2];
            DWORD end = 5;
            got[0] = i;
            got[1] = 0;
            while (words[end] != ENDING) {
                DWORD next = end + 1;
                DWORD kept;
                while ((words[next] & 0x80000000u) != 0 && next < 31) {
                    next++;
                }
                if (words[next] == ENDING) {
                    break;
                }
                kept = words[next];
                words[next] = ENDING;
                got[1] = (got[1] << 1) | accepts(words);
                words[next] = kept;
                end = next;
            }
            d3d_words("prefix", 0, got, 2);
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8psvalid");
    arguments();
    destinations();
    registers();
    lengths();
    reduced();
    put("d3d8psvalid: end\r\n");
    ExitProcess(42);
}
