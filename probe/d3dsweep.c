/*
 * 組み立てた入れ物への D3DReflect の答え (d3dcompiler_47.dll)。語ごとに違う数を置いた区画で、どの欄がどの語から来るかと、
 * 欠けた区画・短い区画・同じ役目の区画が二つあるときの選び方を書く。
 */
#include "dxbc.h"
#define SHADERS_ONLY
#define NO_SHADERS
#include "d3drefl.c"

static DWORD box[2048];
static DWORD filled;
static DWORD chunk_at[16];
static DWORD chunks;

static void begin(void) {
    chunks = 0;
    filled = 0;
}
static DWORD bodies[2048];

/* 印 `tag` の区画を足す。 */
static void add(const char *tag, const void *data, DWORD size) {
    unsigned char *to = (unsigned char *)bodies;
    DWORD i;
    chunk_at[chunks++] = filled;
    for (i = 0; i < 4; i++) {
        to[filled + i] = (unsigned char)tag[i];
        to[filled + 4 + i] = (unsigned char)(size >> (8 * i));
    }
    for (i = 0; i < size; i++) {
        to[filled + 8 + i] = ((const unsigned char *)data)[i];
    }
    filled += 8 + size;
}

/* `tag` の区画があるか。 */
static int have(const char *tag) {
    DWORD i;
    for (i = 0; i < chunks; i++) {
        const char *at = (const char *)bodies + chunk_at[i];
        if (at[0] == tag[0] && at[1] == tag[1] && at[2] == tag[2] && at[3] == tag[3]) {
            return 1;
        }
    }
    return 0;
}

static int bare;

static DWORD finish(void) {
    static const DWORD NONE[2] = {0, 8};
    if (!bare && !have("ISGN") && !have("ISG1")) {
        add("ISGN", NONE, 8);
    }
    if (!bare && !have("OSGN") && !have("OSG1") && !have("OSG5")) {
        add("OSGN", NONE, 8);
    }
    {
    DWORD i, head = 32 + 4 * chunks;
    unsigned char *to = (unsigned char *)box;
    box[0] = 0x43425844;
    box[5] = 1;
    box[6] = head + filled;
    box[7] = chunks;
    for (i = 0; i < chunks; i++) {
        box[8 + i] = head + chunk_at[i];
    }
    for (i = 0; i < filled; i++) {
        to[head + i] = ((unsigned char *)bodies)[i];
    }
    seal(box);
    }
    return box[6];
}

static void done(const char *title) {
    DWORD size = finish();
    reflect(title, (const unsigned char *)box, size);
}

/* 一つの部品の答えだけを書く。 */
static void brief(const char *title, DWORD number, DWORD output) {
    void *made = NULL;
    DWORD size = finish(), i, level[2] = {0xCCCCCCCC, 0xCCCCCCCC}, result;
    result = D3DReflect(box, size, REFLECTION, &made);
    put(title);
    hex(number);
    put(" ->");
    hex(result);
    if (result == 0) {
        clear();
        CALL1(made, 3, desc);
        put(" version");
        hex(desc[0]);
        put(" in");
        hex(desc[5]);
        put(" out");
        hex(desc[6]);
        put(" patch");
        hex(desc[29]);
        put(" count");
        hex(desc[7]);
        hex(desc[37]);
        put(" sample");
        hex(CALL0(made, 17));
        put(" level");
        hex(CALL1(made, 19, level));
        hex(level[0]);
        put(" needs");
        hex(CALL0(made, 21));
        for (i = 0; i < output; i++) {
            clear();
            put(CALL2(made, 8, i, desc) == 0 ? " out" : " fail");
            if (desc[0] != 0xCCCCCCCC) {
                name(desc[0]);
                hex(desc[3]);
            }
        }
        CALL0(made, 2);
    }
    put("\r\n");
}

static DWORD words[512];
static DWORD program[4] = {0x00010050, 4, 0x0100086A, 0x0100003E};

/* 一つの名前の並ぶ署名 (`stride` は 24・28・32)。 */
static DWORD signature(const char *const *names, DWORD many, DWORD stride, DWORD value) {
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
        entry[2] = value;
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


static void nine_of(const char *title, DWORD version, DWORD token, DWORD at) {
    static DWORD nine[16];
    DWORD k;
    for (k = 0; k < 16; k++) nine[k] = 0;
    nine[0] = 0x40; nine[1] = 0xFFFF0200; nine[2] = 8; nine[3] = at * 4; nine[at] = token; nine[15] = 0xFFFF;
    program[0] = version;
    begin(); add("Aon9", nine, 64); add("SHDR", program, 16); brief(title, token, 0);
}

static DWORD level_of(DWORD *level) {
    void *made = NULL;
    DWORD size = finish(), result = D3DReflect(box, size, REFLECTION, &made);
    level[0] = 0xCCCCCCCC;
    if (result == 0) { result = CALL1(made, 19, level); CALL0(made, 2); }
    return result;
}
static DWORD last[3], from, before;
static void note(const char *title, DWORD number, DWORD result, DWORD level, int first, int end) {
    if (!first && (end || result != last[0] || level != last[1])) {
        put(title); hex(from); hex(before); put(" ->"); hex(last[0]); hex(last[1]); put("\r\n");
    }
    if (first || result != last[0] || level != last[1]) { last[0] = result; last[1] = level; from = number; }
    before = number;
}
static void set_nine(DWORD token) {
    static DWORD nine[16];
    nine[0] = 0x40; nine[1] = 0xFFFF0200; nine[2] = 8; nine[3] = 52; nine[13] = token; nine[14] = 0xFFFF;
    add("Aon9", nine, 64);
}
void entry(void) {
    
    static const DWORD BODIES[][9] = {
        {0x50, 5, 0x0100003A, 0x0100106A, 0x0100003E}, {0x50, 6, 0x0200005F, 7, 0x0100106A, 0x0100003E}, {0x50, 6, 0x05000036, 0, 0, 0, 0},
        {0x50, 9, 0x05000036, 0x00102012, 0, 0x4001, 0, 0x0100106A, 0x0100003E}, {0x50, 6, 0x0100006A, 0x0100003A, 0x0100206A, 0x0100003E}, {0x50, 5, 0x02000058, 0, 0x0100106A},
        {0x50050, 9, 0x0100003A, 0x0400009B, 2, 3, 5, 0x0100003E, 0x0100003E}, {0x50, 3, 0x0200006A, 0x0100106A}};
    DWORD i, k, level[2], result, size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 2; i++) {
        for (k = 0; k < 0x600; k++) { program[0] = 0x40; begin(); add("SHDR", program, 16); set_nine((i ? 0x4C560000 : 0x4C500000) | k); result = level_of(level); note(i ? "vs library token" : "ps library token", k, result, level[0], k == 0, 0); }
        note("token", 0, 0, 0, 0, 1);
    }
    for (k = 0; k < 0x100; k++) { program[0] = 0xFFF00000 | k; begin(); add("SHEX", program, 16); result = level_of(level); note("program library", k, result, level[0], k == 0, 0); }
    note("program library", 0, 0, 0, 0, 1);
    program[0] = 0x50; begin(); add("SHEX", program, 16); set_nine(0); result = level_of(level); put("token 0 of 50"); hex(result); hex(level[0]); put("\r\n");
    program[0] = 0x60; begin(); add("SHEX", program, 16); set_nine(0); result = level_of(level); put("token 0 of 60"); hex(result); hex(level[0]); put("\r\n");
    program[0] = 0x50060; begin(); add("SHEX", program, 16); set_nine(0xFFFF0201); result = level_of(level); put("token of 60"); hex(result); hex(level[0]); put("\r\n");
    for (k = 0; k <= 0x800; k++) {
        DWORD code[4]; void *made; code[0] = 0x50; code[1] = 4; code[2] = 0x01000000 | k; code[3] = 0x0100106A; result = 2;
        if (k < 0x800) { begin(); add("SHEX", code, 16); size = finish(); if (D3DReflect(box, size, REFLECTION, &made) == 0) { result = CALL0(made, 21); CALL0(made, 2); } }
        note("opcode", k, result, 0, k == 0, k == 0x800);
    }
    program[0] = 0x40;
    for (i = 0; i < 3; i++) {
        words[0] = 8; words[1] = 0;
        begin(); add("SHDR", program, 16); set_nine(i == 0 ? 0xFFFF0200 : i == 1 ? 0xFFFF0201 : 0xFFFF0300); add("SFI0", words, 8); result = level_of(level); put("nine and 64 views"); hex(i); hex(result); hex(level[0]); put("\r\n");
    }
    for (i = 0; i < sizeof BODIES / sizeof BODIES[0]; i++) {
        void *made; DWORD sizes[3] = {0xCCCCCCCC, 0xCCCCCCCC, 0xCCCCCCCC};
        begin(); add("SHEX", BODIES[i], 36); size = finish(); put("body"); hex(i);
        result = D3DReflect(box, size, REFLECTION, &made); hex(result);
        if (result == 0) { hex(CALL0(made, 21)); hex(CALL3(made, 20, &sizes[0], &sizes[1], &sizes[2])); hex(sizes[0]); hex(sizes[1]); hex(sizes[2]); CALL0(made, 2); }
        put("\r\n");
    }
    program[0] = 0x50;
    for (i = 0; i < 12; i++) {
        static const char *const ONE[] = {"ONE", "TWOTWO"};
        size = signature(ONE, 2, 24, 0);
        if (i == 0) words[0] = 3; if (i == 1) words[0] = 100; if (i == 2) words[0] = 0xFFFFFFFF; if (i == 3) words[1] = 12; if (i == 4) words[1] = size; if (i == 5) words[1] = 0xFFFFFF00;
        if (i == 6) words[2] = size; if (i == 7) words[2] = 0; if (i == 8) words[2] = 0xFFFFFF00; if (i == 9) size -= 4; if (i == 10) size = 48; if (i == 11) size = 24;
        begin(); add("SHEX", program, 16); add("ISGN", words, size); { void *made; put("signature"); hex(i); hex(D3DReflect(box, finish(), REFLECTION, &made)); put("\r\n"); }
    }
    { void *made; begin(); add("SHEX", program, 16); size = finish(); bare = 1; begin(); add("SHEX", program, 16); size = finish(); put("no parts no out"); hex(D3DReflect(box, size, REFLECTION, NULL)); hex(D3DReflect(box, size, words, &made)); put("\r\n"); }
    ExitProcess(42);
}
