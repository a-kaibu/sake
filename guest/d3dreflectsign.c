/*
 * 組み立てた入れ物の署名の区画への D3DReflect の答え: 画素シェーダーの決まった意味の番号、同じ役目の区画の選び方、短い署名。
 */
#include "d3dreflectbox.h"

/* 名前 `names` の並ぶ、一つ `stride` バイト (24・28・32) の署名。 */
static DWORD signature(const char *const *names, DWORD many, DWORD stride, DWORD system) {
    DWORD i, k, at = 8 + stride * many;
    unsigned char *bytes = (unsigned char *)words;
    words[0] = many;
    words[1] = 8;
    for (i = 0; i < many; i++) {
        DWORD *entry = words + 2 + i * stride / 4;
        if (stride > 24) {
            *entry++ = 0x51;
        }
        entry[0] = at;
        entry[1] = 0x10 + i;
        entry[2] = system;
        entry[3] = 3;
        entry[4] = 0x20 + i;
        entry[5] = 0xF1E2030F;
        if (stride == 32) {
            entry[6] = 0x61;
        }
        for (k = 0; names[i][k] != 0; k++) {
            bytes[at++] = (unsigned char)names[i][k];
        }
        bytes[at++] = 0;
    }
    return (at + 3) & ~3u;
}

static const char *const ONE[] = {"ONE"};
static const char *const TWO[] = {"TWO", "THREE"};

static void signatures(void) {
    static const char *const NAMES[] = {"SV_Target", "sv_target", "SV_Depth", "sV_dEPTH", "SV_DepthGreaterEqual", "SV_DepthLessEqual", "SV_Coverage", "SV_StencilRef", "SV_InnerCoverage", "SV_Position", "SV_Targets", "SV_Dept", "COLOR"};
    static const char *const IN[] = {"ISGN", "ISG1"}, *const OUT[] = {"OSGN", "OSG5", "OSG1"}, *const PATCH[] = {"PCSG", "PSG1"};
    static const DWORD SIZES[][2] = {{0, 0}, {0, 1}, {0, 3}, {0, 4}, {0, 5}, {0, 8}, {0, 9}, {1, 1}, {1, 4}, {2, 1}, {2, 4}, {2, 24}, {3, 1}, {3, 40}};
    static const char *const KINDS[] = {"ISGN", "OSG5", "PSG1"};
    static const DWORD STRIDES[] = {24, 28, 32}, NONE[2] = {0, 8};
    DWORD i, k, size;
    for (i = 0; i < 2; i++) {
        size = signature(NAMES, SOME(NAMES), 24, i * 5);
        with_program(0x50);
        add("OSGN", words, size);
        reflect("pixel output", box, finish());
        with_program(0x10050);
        add("OSGN", words, size);
        reflect("vertex output", box, finish());
    }
    size = signature(NAMES, 4, 32, 0);
    with_program(0x50);
    add("ISG1", words, size);
    add("PSG1", words, size);
    reflect("pixel input and patch", box, finish());
    for (i = 0; i < 2; i++) {
        with_program(0x50);
        for (k = 0; k < 2; k++) {
            DWORD one = i ? 1 - k : k;
            size = signature(one ? TWO : ONE, one ? 2 : 1, one ? 32 : 24, 0);
            add(IN[one], words, size);
        }
        for (k = 0; k < 3; k++) {
            DWORD one = i ? 2 - k : k;
            size = signature(one == 1 ? TWO : ONE, one == 1 ? 2 : 1, 24 + 4 * one, one);
            add(OUT[one], words, size);
        }
        for (k = 0; k < 2; k++) {
            DWORD one = i ? 1 - k : k;
            size = signature(one ? TWO : ONE, one ? 2 : 1, one ? 32 : 24, 0);
            add(PATCH[one], words, size);
        }
        reflect(i ? "new first" : "old first", box, finish());
        with_program(0x50);
        for (k = 0; k < 2; k++) {
            DWORD one = i ? 2 - k : 1 + k;
            size = signature(one == 1 ? TWO : ONE, one == 1 ? 2 : 1, 24 + 4 * one, one);
            add(OUT[one], words, size);
        }
        reflect(i ? "one first" : "five first", box, finish());
    }
    size = signature(ONE, 1, 24, 0);
    with_program(0x50);
    add("ISGN", words, size);
    size = signature(TWO, 2, 24, 0);
    add("ISGN", words, size);
    reflect("same twice", box, finish());
    /* 最後の区画の、受けない大きさと、要素が次の区画の頭にまたがる大きさ。 */
    for (i = 0; i < SOME(SIZES); i++) {
        for (k = 0; k < 3; k++) {
            DWORD many = SIZES[i][0], bytes = many == 0 ? SIZES[i][1] : 8 + STRIDES[k] * many - SIZES[i][1];
            words[0] = many;
            words[1] = 8;
            with_program(0x50);
            if (k != 0) {
                add("ISGN", NONE, 8);
            }
            if (k != 1) {
                add("OSGN", NONE, 8);
            }
            add(KINDS[k], words, bytes);
            say(KINDS[k]);
            hex(many);
            brief(" bytes", bytes);
        }
    }
    for (i = 1; i < 3; i++) {
        for (k = 0; k < 3; k++) {
            size = signature(TWO, i, STRIDES[k], 0);
            with_program(0x50);
            add(KINDS[k], words, 4 + STRIDES[k] * i);
            hex(size);
            reflect(KINDS[k], box, finish());
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    signatures();
    flush();
    ExitProcess(42);
}
