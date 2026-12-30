/*
 * 組み立てた入れ物への D3DReflect の答え: 要る区画、統計の欄と大きさ、版と機能レベル、機能の旗、宣言の並びの終わり。
 */
#include "d3dreflectbox.h"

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

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    parts();
    statistics();
    levels();
    declarations();
    flush();
    ExitProcess(42);
}
