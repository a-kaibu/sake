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

/* 飽和して書いたレジスターを、修飾して読む形。版・書く先 (r0・r1・t0)・読む命令・引数の位置ごとに、受ける修飾子をビットで書く。 */
static void saturated(void) {
    static const DWORD shifts[] = {0, 1u << 20, 1u << 20 | 0xFu << 24, 0xFu << 24, 1u << 24};
    DWORD minor, shift, kind, op, at, form, i;
    for (minor = 1; minor <= 3; minor++) {
        for (shift = 0; shift < COUNT(shifts); shift++) {
            for (kind = 0; kind < 3; kind++) {
                DWORD from = kind == 0 ? TEMP(0) : kind == 1 ? TEMP(1) : ADDRESS(0);
                for (op = 0; op < 5; op++) {
                    DWORD got[5];
                    got[0] = minor * 256 + shift * 16 + kind;
                    got[1] = operations[op][0];
                    got[2] = 0;
                    got[3] = 0;
                    got[4] = 0;
                    for (at = 0; at < operations[op][1]; at++) {
                        for (form = 0; form < 18; form++) {
                            begin(minor);
                            put_word(1);
                            put_word(from | ALL | shifts[shift]);
                            put_word(INPUT(0) | PLAIN);
                            put_word(operations[op][0]);
                            put_word(TEMP(0) | ALL);
                            for (i = 0; i < operations[op][1]; i++) {
                                if (i == at) {
                                    put_word(from | (form < 9 ? PLAIN | (form << 24) : 0x00FF0000u | ((form - 9) << 24)));
                                } else {
                                    put_word(filler(minor, i));
                                }
                            }
                            got[2 + at] |= made() << form;
                        }
                    }
                    d3d_words("saturated", 0, got, 5);
                }
            }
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
    saturated();
    put("d3d8psvalid: end\r\n");
    ExitProcess(42);
}
