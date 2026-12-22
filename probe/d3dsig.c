/*
 * 組み立てた入れ物への D3DReflect の答え: 要る区画、統計の欄と大きさ、版と機能レベル、機能の旗、宣言の並びの終わり、画素シェーダーの
 * 決まった意味の番号、同じ役目の区画の選び方、短い署名。
 */
#include "d3dreflect.h"
#include "dxbc.h"

#define SOME(list) (sizeof list / sizeof list[0])

static DWORD box[1024];
static DWORD bodies[1024];
static DWORD filled;
static DWORD places[8];
static DWORD chunks;
static DWORD words[256];

static void begin(void) {
    chunks = 0;
    filled = 0;
}

/* 印 `tag` の区画を足す。 */
static void add(const char *tag, const void *data, DWORD size) {
    unsigned char *to = (unsigned char *)bodies;
    DWORD i;
    places[chunks++] = filled;
    for (i = 0; i < 4; i++) {
        to[filled + i] = (unsigned char)tag[i];
        to[filled + 4 + i] = (unsigned char)(size >> (8 * i));
    }
    for (i = 0; i < size; i++) {
        to[filled + 8 + i] = ((const unsigned char *)data)[i];
    }
    filled += 8 + size;
}

/* 印の先頭の 3 文字が `tag` と同じ区画があるか。 */
static int have(const char *tag) {
    DWORD i;
    for (i = 0; i < chunks; i++) {
        const char *at = (const char *)bodies + places[i];
        if (at[0] == tag[0] && at[1] == tag[1] && at[2] == tag[2]) {
            return 1;
        }
    }
    return 0;
}

/* 足した区画の入れ物を `box` に作り、大きさを返す。 */
static DWORD pack(void) {
    DWORD i, head = 32 + 4 * chunks;
    unsigned char *to = (unsigned char *)box;
    box[0] = 0x43425844;
    box[5] = 1;
    box[6] = head + filled;
    box[7] = chunks;
    for (i = 0; i < chunks; i++) {
        box[8 + i] = head + places[i];
    }
    for (i = 0; i < filled; i++) {
        to[head + i] = ((unsigned char *)bodies)[i];
    }
    seal(box);
    return box[6];
}

/* 足した区画に、足りなければ空の入力と出力の署名を足して、入れ物を作る。 */
static DWORD finish(void) {
    static const DWORD NONE[2] = {0, 8};
    if (!have("ISG")) {
        add("ISGN", NONE, 8);
    }
    if (!have("OSG")) {
        add("OSGN", NONE, 8);
    }
    return pack();
}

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

static void with_program(DWORD version) {
    DWORD program[2];
    program[0] = version;
    program[1] = 2;
    begin();
    add("SHEX", program, 8);
}

/* 作った入れ物の、版・機能レベル・要る機能・組の大きさだけを書く。 */
static void brief(const char *title, DWORD number) {
    void *made = NULL;
    DWORD level = 0xCCCCCCCC, sizes[3], result = D3DReflect(box, finish(), REFLECTION, &made);
    say(title);
    hex(number);
    say(" ->");
    hex(result);
    if (result == 0) {
        clear();
        CALL1(made, 3, desc);
        hex(desc[0]);
        hex(CALL1(made, 19, &level));
        hex(level);
        hex(CALL0(made, 21));
        hex(CALL3(made, 20, &sizes[0], &sizes[1], &sizes[2]));
        hex(sizes[0]);
        hex(sizes[1]);
        hex(sizes[2]);
        hex(CALL0(made, 2));
    }
    say("\r\n");
}

/* 9 の代の本体 (先頭の語が `token`) を足す。 */
static void add_nine(DWORD token) {
    DWORD nine[16], k;
    for (k = 0; k < 16; k++) {
        nine[k] = 0;
    }
    nine[0] = 0x40;
    nine[1] = 0xFFFF0200;
    nine[2] = 8;
    nine[3] = 52;
    nine[13] = token;
    nine[14] = 0xFFFF;
    add("Aon9", nine, 64);
}

static void parts(void) {
    static const char *const TAGS[] = {"ISGN", "OSGN", "SHEX", "SHDR", "STAT", "PCSG"};
    static const DWORD NONE[2] = {0, 8}, PROGRAM[2] = {0x50, 2};
    static DWORD stat[37];
    DWORD i, k, size;
    for (i = 0; i < 64; i++) {
        void *made = (void *)0xAAAAAAAA;
        begin();
        for (k = 0; k < SOME(TAGS); k++) {
            if (((i >> k) & 1) != 0) {
                add(TAGS[k], k == 4 ? stat : k == 2 || k == 3 ? PROGRAM : NONE, k == 4 ? 148 : 8);
            }
        }
        size = pack();
        say("parts");
        hex(i);
        hex(D3DReflect(box, size, REFLECTION, NULL));
        hex(D3DReflect(box, size, REFLECTION, &made));
        if (made != (void *)0xAAAAAAAA) {
            CALL0(made, 2);
            say(" made");
        }
        say("\r\n");
    }
}

static void statistics(void) {
    static const DWORD SIZES[] = {112, 116, 148};
    DWORD stat[48], i;
    for (i = 0; i < 48; i++) {
        stat[i] = 0x100 + i;
    }
    for (i = 0; i <= 192; i += 4) {
        with_program(0x50);
        add("STAT", stat, i);
        brief("stat bytes", i);
    }
    with_program(0x50);
    add("STAT", stat, 146);
    brief("stat bytes", 146);
    for (i = 0; i < SOME(SIZES); i++) {
        with_program(0x50);
        add("STAT", stat, SIZES[i]);
        reflect("stat", box, finish());
    }
    with_program(0x50);
    add("STAT", stat, 116);
    add("STAT", stat + 4, 116);
    reflect("stat twice", box, finish());
}

static void levels(void) {
    static const DWORD LOW[] = {0, 1, 0x0F, 0x10, 0x11, 0x12, 0x14, 0x15, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x2F, 0x30, 0x31, 0x3F, 0x40, 0x41, 0x42, 0x4F, 0x50, 0x51, 0x52, 0x60, 0xFF};
    static const DWORD STAGES[] = {0, 1, 2, 3, 4, 5, 6, 7, 0xFFEF, 0xFFF0, 0xFFF1, 0xFFFE, 0xFFFF};
    static const DWORD TOKENS[] = {0, 1, 0xFF, 0x100, 0x101, 0x102, 0x104, 0x105, 0x1FF, 0x200, 0x201, 0x202, 0x203, 0x204, 0x205, 0x264, 0x265, 0x266, 0x2FE, 0x2FF, 0x300, 0x301, 0x3FE, 0x3FF, 0x400, 0x401, 0x402, 0x500, 0x501, 0x502, 0x600, 0xFFFF};
    static const DWORD KINDS[] = {0xFFFF0000, 0xFFFE0000, 0x4C500000, 0x4C560000, 0xFFFD0000, 0, 0x10000};
    static const DWORD FEATURES[] = {0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x80000000, 0x2004, 0x0C, 0x24, 0x3FF7, 0xFFFFFFF7, 0xFFFFFFFF};
    DWORD i, k;
    for (i = 0; i < SOME(STAGES); i++) {
        for (k = 0; k < SOME(LOW); k++) {
            with_program(STAGES[i] << 16 | LOW[k]);
            brief("version", STAGES[i] << 16 | LOW[k]);
        }
    }
    with_program(0xFFFFFFFF);
    brief("version", 0xFFFFFFFF);
    with_program(0x3150);
    brief("version", 0x3150);
    for (i = 0; i < SOME(KINDS); i++) {
        for (k = 0; k < SOME(TOKENS); k++) {
            with_program(0x40);
            add_nine(KINDS[i] | TOKENS[k]);
            brief("token", KINDS[i] | TOKENS[k]);
        }
    }
    with_program(0x50050);
    add_nine(0xFFFF0201);
    brief("compute with token", 0xFFFF0201);
    with_program(0x50060);
    add_nine(0);
    brief("unknown with token", 0);
    for (i = 0; i < SOME(FEATURES); i++) {
        static const DWORD VERSIONS[] = {0x40, 0x50, 0x51, 0x50041, 0x60, 0x30};
        words[0] = FEATURES[i];
        words[1] = 0x77;
        for (k = 0; k < SOME(VERSIONS); k++) {
            with_program(VERSIONS[k]);
            add("SFI0", words, 8);
            brief("features", FEATURES[i]);
        }
        with_program(0x40);
        add("SFI0", words, 8);
        add_nine(0xFFFF0201);
        brief("features with token", FEATURES[i]);
    }
}

static void declarations(void) {
    static const DWORD BODIES[][9] = {
        {0x50, 5, 0x02000068, 1, 0x0100106A},
        {0x50, 6, 0x0100003E, 0x0100106A, 0x0100206A, 0x0100003E},
        {0x50, 4, 0x0100106A, 0x0100206A},
        {0x50, 2, 0x0100106A},
        {0x50, 9, 0x35, 5, 0x0100106A, 0x0100106A, 0x0100106A, 0x0100206A, 0x0100003E},
        {0x50050, 7, 0x0400009B, 2, 3, 5, 0x0100106A},
        {0x50050, 7, 0x0100106A, 0x0400009B, 7, 11, 13},
        {0x50050, 9, 0x0100003A, 0x0400009B, 2, 3, 5, 0x0100003E, 0x0100003E},
        {0x50, 6, 0x0100006A, 0x0100003A, 0x0100206A, 0x0100003E},
        {0x50, 3, 0x0100106A, 0x0100206A},
    };
    DWORD i, code[9] = {0};
    for (i = 0; i < SOME(BODIES); i++) {
        begin();
        add("SHEX", BODIES[i], 36);
        brief("body", i);
    }
    for (i = 0; i < 32; i++) {
        code[0] = 0x50;
        code[1] = 3;
        code[2] = 0x0100006A ^ (1u << i);
        if (i >= 11 && i < 24) {
            begin();
            add("SHEX", code, 12);
            brief("flag", i);
        }
    }
    /* 続く旗の宣言まで読み進める命令だけを書く (0xEC 以上は Windows が落ちる)。 */
    say("opcodes");
    for (i = 0; i < 0xEC; i++) {
        void *made = NULL;
        code[0] = 0x50;
        code[1] = 4;
        code[2] = 0x01000000 | i;
        code[3] = 0x0100106A;
        begin();
        add("SHEX", code, 36);
        if (i != 0x35 && i != 0x9B && D3DReflect(box, finish(), REFLECTION, &made) == 0) {
            if (CALL0(made, 21) != 0) {
                hex(i);
            }
            CALL0(made, 2);
        }
    }
    say("\r\n");
}

static void signatures(void) {
    static const char *const NAMES[] = {"SV_Target", "sv_target", "SV_Depth", "sV_dEPTH", "SV_DepthGreaterEqual", "SV_DepthLessEqual", "SV_Coverage", "SV_StencilRef", "SV_InnerCoverage", "SV_Position", "SV_Targets", "SV_Dept", "COLOR"};
    static const char *const IN[] = {"ISGN", "ISG1"}, *const OUT[] = {"OSGN", "OSG5", "OSG1"}, *const PATCH[] = {"PCSG", "PSG1"};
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
    for (i = 0; i <= 8; i += 4) {
        words[0] = 0;
        words[1] = 8;
        with_program(0x50);
        add("ISGN", words, i);
        brief("input bytes", i);
        with_program(0x50);
        add("PCSG", words, i);
        brief("patch bytes", i);
    }
}

void entry(void) {
    static const DWORD SIZES[] = {0, 1, 2, 3, 4, 5, 7, 8, 9, 12, 16, 24, 31, 32, 33, 35, 36, 40, 41, 42, 44, 56, 60, 72};
    static const char *const TWO[] = {"AB", "CD"};
    static const char *const TAGS[] = {"ISGN", "OSGN", "PCSG", "ISG1"};
    DWORD i, k, n; out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (n = 0; n < 3; n++) for (k = 0; k < 4; k++) for (i = 0; i < SOME(SIZES); i++) {
        DWORD z; for (z = 0; z < 100; z++) words[z] = 0;
        if (n) signature(TWO, n, k == 3 ? 32 : 24, 0);
        with_program(0x50); add(TAGS[k], words, SIZES[i]); say(TAGS[k]); hex(n); flush();
        { void *made = NULL; DWORD r = D3DReflect(box, finish(), REFLECTION, &made); hex(SIZES[i]); say(" ->"); hex(r);
          if (r == 0) { clear(); CALL1(made, 3, desc); hex(desc[5]); hex(desc[6]); CALL0(made, 2); } say("\r\n"); flush(); }
    }
    for (i = 0; i < 9; i++) { static const DWORD V[] = {0x40,0x41,0x50,0x51,0x30,0x20,0x50041,0x50040,0xFFFF0201}; 
        with_program(V[i]); words[0] = 4; add("SFI0", words, 8); brief("four", V[i]); }
    flush();
    ExitProcess(42);
}
