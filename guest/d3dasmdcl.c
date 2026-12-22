/*
 * D3DDisassemble の、宣言の文を確かめる: 資源・定数バッファ・入出力・テッセレーション・インターフェイス・全体の旗。
 */
#include "d3dasm.h"

/* 版ごとの、資源の宣言の引数。 */
static void resources(DWORD version) {
    DWORD ranged = (version & 0xff) >= 0x51, i, k;
    begin(version);
    for (i = 0; i < 32; i++) {
        DWORD texture[] = {ranged ? 0x307e46 : 0x107000, 1, ranged ? 2 : 0x5555, 3, 0x7654, 9}, view[] = {ranged ? 0x31ee46 : 0x11e000, 1, ranged ? 2 : 0x8321, 0xffffffff, 0x4321, 9};
        emit(0x58 | i << 11 | (i & 7) << 16, texture, ranged ? 6 : 3);
        emit(0x9c | i << 11 | (i & 1) << 16 | (i >> 1 & 1) << 17 | (i >> 2 & 1) << 23, view, ranged ? 6 : 3);
    }
    for (i = 0; i < 16; i++) {
        DWORD more = i << 11 | (i & 1) << 16 | (i >> 1 & 1) << 17 | (i >> 2 & 1) << 23;
        DWORD sampler[] = {ranged ? 0x306000 : 0x106000, 1, 2, 3, 9}, buffer[] = {ranged ? 0x308e46 : 0x208e46, 1, 5, 7, 16, 9}, raw[] = {ranged ? 0x307000 : 0x107000, 1, 2, 3, 9}, structured[] = {ranged ? 0x307000 : 0x107000, 1, ranged ? 2 : 0xffffffff, 3, 16, 9};
        emit(0x5a | more, sampler, ranged ? 5 : 2);
        emit(0x59 | more, buffer, ranged ? 6 : 3);
        emit(0x9d | more, raw, ranged ? 5 : 2);
        emit(0x9e | more, structured, ranged ? 6 : 3);
        emit(0xa1 | more, raw, ranged ? 5 : 2);
        emit(0xa2 | more, structured, ranged ? 6 : 3);
    }
    for (k = 0; k < 8; k++) {
        /* 頭の語の後ろの修飾は、宣言の名前にも付く。 */
        DWORD words[] = {0x80000201, 0xc2, 5, 6};
        emit(0x80000068 | k << 11, words, 3);
    }
    show_code("resources", 0x40);
}

static void registers(void) {
    static const DWORD NUMBERS[] = {0x5f, 0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67};
    static const DWORD COUNTS[] = {0, 1, 4, 0x7fffffff, 0xffffffff};
    static const DWORD SINGLE[] = {0x5e, 0x68, 0x90, 0x98, 0x99, 0x9a, 0xce};
    DWORD i, k;
    begin(0x50);
    for (i = 0; i < COUNT_OF(NUMBERS); i++) {
        for (k = 0; k < 16; k++) {
            DWORD words[] = {0x1010f2, k, k};
            emit(NUMBERS[i] | k << 11, words, 3);
        }
    }
    for (k = 0; k < 80; k++) {
        DWORD words[] = {0x102012, 1, k};
        emit(0x67, words, 3);
    }
    show_code("registers", 0x40);
    begin(0x50);
    for (k = 0; k < COUNT_OF(COUNTS); k++) {
        DWORD count = COUNTS[k], three[] = {count, 3, count}, range[] = {0x1010f2, 1, count}, shared[] = {0x11f000, 1, count, count};
        for (i = 0; i < COUNT_OF(SINGLE); i++) {
            emit(SINGLE[i], &count, 1);
        }
        emit(0x69, three, 3);
        emit(0x9b, three, 3);
        emit(0x5b, range, 3);
        emit(0x9f, shared, 3);
        emit(0xa0, shared, 4);
    }
    show_code("counts", 0x40);
}

static void flags(void) {
    static const DWORD NUMBERS[] = {0x5c, 0x5d, 0x6a, 0x93, 0x94, 0x95, 0x96, 0x97, 0x71};
    DWORD i, k;
    begin(0x30050);
    for (i = 0; i < COUNT_OF(NUMBERS); i++) {
        for (k = 0; k < (NUMBERS[i] == 0x5d ? 64 : 16); k++) {
            emit(NUMBERS[i] | k << 11, NULL, 0);
        }
    }
    for (k = 11; k < 24; k++) {
        emit(0x6a | 1u << k, NULL, 0);
    }
    emit(0x6a | 0xfff800, NULL, 0);
    for (i = 0x72; i < 0x75; i++) {
        emit(i, NULL, 0);
    }
    show_code("flags", 0x40);
}

static void linkage(void) {
    static const DWORD TABLE[] = {2, 3, 4, 5, 0xffffffff}, EMPTY[] = {2, 0}, INTERFACE[] = {1, 2, 0x30002, 7, 8}, STREAM[] = {0x110000, 1};
    begin(0x50);
    emit(0x91, TABLE, 5);
    emit(0x91, EMPTY, 2);
    emit(0x92, INTERFACE, 5);
    emit(0x92 | 1u << 11, INTERFACE, 5);
    emit(0x8f, STREAM, 2);
    show_code("linkage", 0x40);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    resources(0x50);
    resources(0x51);
    resources(0x60);
    registers();
    flags();
    linkage();
    ExitProcess(42);
}
