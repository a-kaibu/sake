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
void entry(void) {
    static const DWORD TOKENS[] = {0x200, 0x201, 0xFFFF0000, 0xFFFF0104, 0xFFFE0101, 0xFFFF0203, 0xFFFF0255, 0xFFFF0400, 0x12340200, 0x12340201, 0xFFFFFFFF, 0x0000FFFF, 0xFFFF02FF, 0xFFFFFF00, 0x00010000};
    static const DWORD VERSIONS[] = {0x42, 0x4F, 0x52, 0x5F, 0x70, 0x10, 0x20, 0x3F, 0x80, 0xF0, 0x150, 0x140, 0x1050, 0x90000050, 0x60050, 0x100050};
    static const DWORD BASES[] = {0x40, 0x41, 0x50, 0x51, 0x50050, 0x50040, 0x60, 0x30};
    static const char *const ONE[] = {"SV_Target", "SV_Depth"};
    DWORD i, k, size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof TOKENS / sizeof TOKENS[0]; i++) nine_of("nine", 0x40, TOKENS[i], 13);
    for (i = 0; i < 6; i++) { nine_of("nine of", BASES[i], 0xFFFF0201, 13); nine_of("nine of", BASES[i], 0xFFFF0200, 13); }
    nine_of("nine at 5", 0x40, 0xFFFF0201, 5);
    for (i = 0; i < sizeof VERSIONS / sizeof VERSIONS[0]; i++) { program[0] = VERSIONS[i]; begin(); add("SHEX", program, 16); brief("version", VERSIONS[i], 0); }
    for (i = 0; i < sizeof BASES / sizeof BASES[0]; i++) {
        for (k = 0; k < 7; k++) {
            static const DWORD SETS[] = {1, 8, 0x20, 0xFFFFFFFF, 0, 0x1001, 0x2008};
            DWORD globals[3];
            globals[0] = BASES[i]; globals[1] = 3; globals[2] = 0x0100006A | (k & 1 ? 0x7F000 : 0);
            words[0] = SETS[k]; words[1] = 0;
            begin(); add("SHEX", globals, 12); add("SFI0", words, 8); hex(BASES[i]); hex(globals[2]); brief(" flags", SETS[k], 0);
            begin(); add("SFI0", words, 8); add("SHEX", globals, 12); brief("  flags before", SETS[k], 0);
        }
    }
    /* 旗の宣言の前後に他の命令がある本体と、手前で切れる本体。 */
    for (i = 0; i < 6; i++) {
        static const DWORD BODIES[6][9] = {
            {0x50, 5, 0x02000068, 1, 0x0100106A}, {0x50, 6, 0x0100003E, 0x0100106A, 0x0100206A, 0x0100003E}, {0x50, 4, 0x0100106A, 0x0100206A},
            {0x50, 2, 0x0100106A}, {0x50, 9, 0x35, 5, 0x0100106A, 0x0100106A, 0x0100106A, 0x0100206A, 0x0100003E}, {0x50050, 7, 0x0400009B, 2, 3, 5, 0x0100106A}};
        begin(); add("SHEX", BODIES[i], 36); brief("body", i, 0);
        { void *made; DWORD sizes[3] = {0xCCCCCCCC, 0xCCCCCCCC, 0xCCCCCCCC}; if (D3DReflect(box, box[6], REFLECTION, &made) == 0) { put(" group"); hex(CALL3(made, 20, &sizes[0], &sizes[1], &sizes[2])); hex(sizes[0]); hex(sizes[1]); hex(sizes[2]); put("\r\n"); } }
    }
    program[0] = 0x50;
    size = signature(ONE, 2, 24, 0);
    begin(); add("SHEX", program, 16); add("PCSG", words, size); done("pixel patch");
    for (i = 0; i < 4; i++) {
        size = signature(ONE, 2, 24, 0); words[1] = i == 0 ? 0 : 8;
        if (i == 1) size = 4;
        if (i == 2) { words[0] = 0; size = 8; }
        begin(); add("SHEX", program, 16); add("OSGN", words, i == 3 ? 56 : size); brief("signature", i, i == 3 ? 0 : 2);
    }
    ExitProcess(42);
}
