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

static DWORD words[64];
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

void entry(void) {
    static const char *const OUTPUTS[] = {"SV_Target", "sv_target", "SV_TARGET", "SV_Depth", "sv_depth", "SV_DepthGreaterEqual", "SV_DepthLessEqual", "SV_Coverage", "SV_StencilRef", "SV_InnerCoverage", "SV_Position", "SV_Targets", "SV_Dept", "COLOR"};
    static const char *const ONE[] = {"ONE"};
    static const char *const TWO[] = {"TWO", "THREE"};
    static const DWORD VERSIONS[] = {0x40, 0x41, 0x50, 0x51, 0x10040, 0x20041, 0x30050, 0x40050, 0x50040, 0x50041, 0x50050, 0x50051, 0xFFF00052, 0x60, 0x30, 0, 0xFFFFFFFF};
    static const DWORD LEVELS[] = {0xFFFF0200, 0xFFFF0201, 0xFFFF0202, 0xFFFF0300, 0xFFFE0200, 0xFFFE0201, 0xFFFE0202, 0xFFFE0300, 0};
    DWORD i, k, size;
    static DWORD stat[48], nine[16];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 48; i++) {
        stat[i] = 0x100 + i;
    }
    begin(); add("SHEX", program, 16); add("STAT", stat, 160); done("stat");
    for (i = 0; i <= 160; i += 4) {
        begin(); add("SHEX", program, 16); add("STAT", stat, i); brief("stat bytes", i, 0);
    }
    begin(); add("SHEX", program, 16); add("STAT", stat, 150); brief("stat odd", 150, 0);
    /* 標本ごとに走るかの二つの語。 */
    for (i = 24; i < 30; i++) {
        for (k = 0; k < 48; k++) stat[k] = 0;
        stat[i] = 1;
        begin(); add("SHEX", program, 16); add("STAT", stat, 148); brief("stat word", i, 0);
    }
    for (i = 0; i < sizeof VERSIONS / sizeof VERSIONS[0]; i++) {
        program[0] = VERSIONS[i];
        begin(); add("SHEX", program, 16); brief("version", VERSIONS[i], 0);
        begin(); add("SHDR", program, 16); brief("old version", VERSIONS[i], 0);
    }
    program[0] = 0x50;
    begin(); add("SHEX", program, 0); brief("program bytes", 0, 0);
    begin(); add("SHEX", program, 4); brief("program bytes", 4, 0);
    begin(); add("SHEX", program, 8); brief("program bytes", 8, 0);
    begin(); add("STAT", stat, 148); brief("no program", 0, 0);
    begin(); brief("nothing", 0, 0);
    words[0] = 0x40; words[1] = 2;
    begin(); add("SHEX", program, 16); add("SHDR", words, 8); brief("two programs", 1, 0);
    begin(); add("SHDR", words, 8); add("SHEX", program, 16); brief("two programs", 2, 0);
    for (i = 0; i < sizeof LEVELS / sizeof LEVELS[0]; i++) {
        for (k = 0; k < 16; k++) nine[k] = 0;
        nine[0] = 0x40; nine[1] = 0xFFFF0200; nine[2] = 8; nine[3] = 0x34; nine[13] = LEVELS[i]; nine[14] = 0xFFFF;
        program[0] = 0x40;
        begin(); add("Aon9", nine, 64); add("SHDR", program, 16); brief("nine code", LEVELS[i], 0);
        nine[1] = LEVELS[i]; nine[13] = 0xFFFF0200;
        begin(); add("Aon9", nine, 64); add("SHDR", program, 16); brief("nine head", LEVELS[i], 0);
    }
    program[0] = 0x50;
    for (i = 0; i < 33; i++) {
        words[0] = i == 32 ? 0xFFFFFFFF : 1u << i; words[1] = 0x77;
        begin(); add("SHEX", program, 16); add("SFI0", words, 8); brief("feature", words[0], 0);
    }
    words[0] = 0x15;
    begin(); add("SHEX", program, 16); add("SFI0", words, 4); brief("feature short", 4, 0);
    for (i = 0; i < 32; i++) {
        DWORD globals[3];
        globals[0] = 0x50; globals[1] = 3; globals[2] = 0x0100006A ^ (1u << i);
        if (i >= 11 && i < 24) {
            begin(); add("SHEX", globals, 12); brief("global flag", globals[2], 0);
        }
    }
    for (i = 0; i < 2; i++) {
        for (k = 0; k < 6; k++) {
            program[0] = k * 0x10000 + 0x50;
            size = signature(OUTPUTS, sizeof OUTPUTS / sizeof OUTPUTS[0], 24, i * 5);
            begin(); add("SHEX", program, 16); add(k == 5 ? "OSGN" : "OSGN", words, size); brief("system", i * 5, k == 0 ? 15 : 9);
        }
    }
    program[0] = 0x50;
    size = signature(OUTPUTS, 9, 24, 0);
    begin(); add("SHEX", program, 16); add("ISGN", words, size); done("pixel input");
    size = signature(OUTPUTS, 9, 32, 0);
    begin(); add("SHEX", program, 16); add("OSG1", words, size); done("pixel output of 32");
    for (i = 0; i < 2; i++) {
        static const char *const IN[] = {"ISGN", "ISG1"};
        static const char *const OUT[] = {"OSGN", "OSG5", "OSG1"};
        static const char *const PATCH[] = {"PCSG", "PSG1"};
        begin(); add("SHEX", program, 16);
        for (k = 0; k < 2; k++) { DWORD w = i ? 1 - k : k; size = signature(w ? TWO : ONE, w ? 2 : 1, w ? 32 : 24, 0); add(IN[w], words, size); }
        for (k = 0; k < 3; k++) { DWORD w = i ? 2 - k : k; size = signature(w == 1 ? TWO : ONE, w == 1 ? 2 : 1, 24 + 4 * w, w); add(OUT[w], words, size); }
        for (k = 0; k < 2; k++) { DWORD w = i ? 1 - k : k; size = signature(w ? TWO : ONE, w ? 2 : 1, w ? 32 : 24, 0); add(PATCH[w], words, size); }
        done(i ? "both, new first" : "both, old first");
    }
    bare = 1;
    for (i = 0; i < 64; i++) {
        static const char *const PARTS[] = {"ISGN", "OSGN", "SHEX", "STAT", "PCSG", "SHDR"};
        static const DWORD NONE[2] = {0, 8};
        begin();
        for (k = 0; k < 6; k++) {
            if (((i >> k) & 1) != 0) add(PARTS[k], k == 2 || k == 5 ? (const void *)program : k == 3 ? (const void *)stat : NONE, k == 2 || k == 5 ? 16 : k == 3 ? 148 : 8);
        }
        brief("parts", i, 0);
    }
    bare = 0;
    for (i = 0; i < 2; i++) {
        begin(); add("SHEX", program, 16);
        size = signature(i ? ONE : TWO, i ? 1 : 2, i ? 32 : 28, 0); add(i ? "OSG1" : "OSG5", words, size);
        size = signature(i ? TWO : ONE, i ? 2 : 1, i ? 28 : 32, 0); add(i ? "OSG5" : "OSG1", words, size);
        done("five and one");
    }
    program[0] = 0x30050;
    for (i = 0; i < 6; i++) {
        program[0] = i * 0x10000 + 0x50;
        begin(); add("SHEX", program, 16); size = signature(TWO, 2, 24, 0); add("PCSG", words, size); done("patch of stage");
    }
    program[0] = 0x50;
    for (i = 0; i < 48; i++) stat[i] = 0x200 + i;
    begin(); add("SHEX", program, 16); add("STAT", stat, 116); add("STAT", stat + 4, 116); done("stat twice");
    size = signature(ONE, 1, 24, 0);
    begin(); add("SHEX", program, 16); add("ISGN", words, size); size = signature(TWO, 2, 24, 0); add("ISGN", words, size); done("same twice");
    ExitProcess(42);
}
