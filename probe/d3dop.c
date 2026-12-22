/*
 * 組み立てた入れ物への D3DReflect の答え: 要る区画、統計の欄と大きさ、版と機能レベル、機能の旗、宣言の並びの終わり、画素シェーダーの
 * 決まった意味の番号、同じ役目の区画の選び方、短い署名。
 */
#include "d3dreflect.h"
#include "dxbc.h"
__declspec(dllimport) const char *WINAPI GetCommandLineA(void);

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


void entry(void) {
    const char *line = GetCommandLineA();
    DWORD i, from = 0, mode;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; line[i] != 0; i++) { if (line[i] == ' ') { from = 0; } else if (line[i] >= '0' && line[i] <= '9') { from = from * 10 + line[i] - '0'; } else from = 0; }
    for (i = from; i < 0x600; i++) {
        void *made = NULL; DWORD code[9], k, result; mode = i / 0x200;
        for (k = 0; k < 9; k++) code[k] = 0;
        code[0] = 0x50; code[1] = mode == 0 ? 4 : mode == 1 ? 8 : 8;
        code[2] = (mode == 0 ? 0x01000000 : 0x05000000) | (i & 0x1FF);
        code[mode == 0 ? 3 : 7] = 0x0100106A;
        if ((i & 0x1FF) == 0x35) { code[3] = mode == 0 ? 2 : 5; if (mode == 0) { code[1] = 5; code[4] = 0x0100106A; } }
        if (mode == 2) code[3] = code[4] = code[5] = 1;
        begin(); add("SHEX", code, 36); hex(i); flush(); result = D3DReflect(box, finish(), REFLECTION, &made);
        say(":"); hex(result); if (result == 0) { hex(CALL0(made, 21)); CALL0(made, 2); }
        say("\r\n"); flush();
    }
    ExitProcess(42);
}
