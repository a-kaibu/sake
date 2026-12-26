/*
 * ScriptStringOut が、隣の部分の字の重なる濃さを足し合わせるか、部分ごとに重ねるかを、書体の字形の置き換え表 (GSUB) ごとに読むゲスト。
 *
 * 表に入れる文字の種類の札と文字列を替えて詰めて描き、同じグリフを ExtTextOutW で幾つかに分けて描いた画素と等しくなる分け方を全て書く。
 * 分け方の番号は、k 文字目と k + 1 文字目の間で分けるときに k 番目のビットが立つ数 (0 は一度に描く)。
 */
#include "uspface.h"

IMPORT BOOL WINAPI RemoveFontMemResourceEx(HANDLE font);

#define COUNT 4
/* 比べる範囲。詰めた文字列はこの中に収まる。 */
#define ACROSS 44
#define DOWN 34

static DWORD drawn_bits[DOWN][ACROSS];
static BYTE work[sizeof(FONT_OS2) + 64];

static void cleared_box(void) {
    int x, y;
    for (y = 0; y < DOWN; y++) {
        for (x = 0; x < ACROSS; x++) bits[y * WIDE + x] = GROUND;
    }
}

static BOOL same(void) {
    int x, y;
    for (y = 0; y < DOWN; y++) {
        for (x = 0; x < ACROSS; x++) {
            if (bits[y * WIDE + x] != drawn_bits[y][x]) return FALSE;
        }
    }
    return TRUE;
}

/* 分け方 `cuts` で描く。 */
static void split(const WORD *line, const int *wide, int cuts) {
    int first = 0, left = 5, right = 5, i;
    cleared_box();
    for (i = 0; i < COUNT; i++) {
        right += wide[i];
        if (i == COUNT - 1 || (cuts >> i & 1)) {
            ExtTextOutW(dc, left, 4, 0x10, NULL, (const WCHAR *)line + first, i + 1 - first, wide + first);
            first = i + 1;
            left = right;
        }
    }
}

static unsigned get16(unsigned at) {
    return (unsigned)work[at] << 8 | work[at + 1];
}

static unsigned get32(unsigned at) {
    return get16(at) << 16 | get16(at + 2);
}

static unsigned put16(unsigned at, unsigned v) {
    work[at] = (BYTE)(v >> 8);
    work[at + 1] = (BYTE)v;
    return at + 2;
}

static unsigned put32(unsigned at, unsigned v) {
    return put16(put16(at, v >> 16), v & 0xFFFF);
}

static void tagged(unsigned at, const char *tag) {
    int i;
    for (i = 0; i < 4; i++) work[at + (unsigned)i] = (BYTE)tag[i];
}

/* 表の札 `tag` のある、表の一覧の場所。 */
static unsigned listed(const char *tag) {
    unsigned at = 12;
    while (work[at] != (BYTE)tag[0] || work[at + 1] != (BYTE)tag[1] || work[at + 2] != (BYTE)tag[2] || work[at + 3] != (BYTE)tag[3]) at += 16;
    return at;
}

/* '1' から '9' をグリフ 1 から 9 に向け、十の数字を揃える。 */
static void digits_mapped(void) {
    const unsigned table = get32(listed("cmap") + 8), format = table + get32(table + 8), twice = get16(format + 6);
    unsigned at;
    for (at = format + 14; get16(at) != 0x31; at += 2) {}
    put16(at, 0x39);
    put16(at + 2 + 2 * twice, 0xFFD0);
}

/* post の代わりに、`tags` (4 文字ずつ) の文字の種類だけがある GSUB を置く。答えは書体の大きさ。 */
static unsigned substitutes(const char *tags, unsigned count) {
    const unsigned at = sizeof(FONT_OS2), scripts = at + 10, script = scripts + 2 + 6 * count, features = script + 10;
    const unsigned entry_at = listed("post");
    unsigned p, i;
    p = put32(at, 0x00010000);
    p = put16(p, 10);
    p = put16(p, features - at);
    p = put16(p, features + 2 - at);
    p = put16(p, count);
    for (i = 0; i < count; i++) {
        tagged(p, tags + 4 * i);
        p = put16(p + 4, script - scripts);
    }
    p = put16(p, 4);
    p = put16(p, 0);
    p = put16(p, 0);
    p = put16(p, 0xFFFF);
    p = put16(p, 0);
    p = put32(p, 0);
    tagged(entry_at, "GSUB");
    put32(entry_at + 8, at);
    put32(entry_at + 12, p - at);
    return p;
}

/* 名前の終わりの二文字を通し番号にして登録し、同じになる分け方を書く。 */
static void joined(const WCHAR *text, unsigned size) {
    static int serial;
    static int wide[ROOM];
    static WORD line[COUNT];
    static char face[] = "Kikizake 7e471000";
    const unsigned names = listed("name"), end = get32(names + 8) + get32(names + 12);
    const char tens = (char)('a' + serial / 16), ones = (char)('a' + serial % 16);
    void *string = NULL;
    HGDIOBJ made_font, old;
    HANDLE added;
    DWORD count;
    unsigned i;
    int cuts, x, y;
    serial++;
    for (i = get32(names + 8); i + 16 <= end; i++) {
        if (get32(i) == 0x00370065 && get32(i + 4) == 0x00340037) {
            work[i + 13] = (BYTE)tens;
            work[i + 15] = (BYTE)ones;
        }
    }
    face[15] = tens;
    face[16] = ones;
    added = AddFontMemResourceEx(work, size, NULL, &count);
    made_font = CreateFontA(-26, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, face);
    old = SelectObject(dc, made_font);
    ScriptStringAnalyse(dc, text, COUNT, ROOM, -1, 0x88, 25, NULL, NULL, NULL, NULL, NULL, &string);
    ScriptStringGetLogicalWidths(string, wide);
    GetGlyphIndicesW(dc, text, COUNT, line, 0);
    cleared_box();
    ScriptStringOut(string, 5, 4, 0, NULL, 0, 0, 0);
    ScriptStringFree(&string);
    for (y = 0; y < DOWN; y++) {
        for (x = 0; x < ACROSS; x++) drawn_bits[y][x] = bits[y * WIDE + x];
    }
    for (cuts = 0; cuts < 1 << (COUNT - 1); cuts++) {
        split(line, wide, cuts);
        if (same()) {
            put(" ");
            number(cuts);
        }
    }
    SelectObject(dc, old);
    DeleteObject(made_font);
    RemoveFontMemResourceEx(added);
}

static void fresh(void) {
    unsigned i;
    for (i = 0; i < sizeof(FONT_OS2); i++) work[i] = FONT_OS2[i];
}

static void with(const WCHAR *text, const char *tags, unsigned count) {
    fresh();
    digits_mapped();
    put(" [");
    put(tags);
    put("]");
    joined(text, count ? substitutes(tags, count) : (unsigned)sizeof(FONT_OS2));
}

void entry(void) {
    static const struct { WCHAR unit; const char *tags; } KINDS[] = {
        {0xc, NULL}, {0x21, NULL}, {0x23, NULL}, {0x30, NULL}, {0x41, NULL}, {0xb2, NULL}, {0x391, "greklatn"}, {0x401, "cyrllatn"}, {0x3041, "kanalatn"}, {0x3005, "hanilatn"}, {0x3000, "hanilatn"}, {0xe, NULL}, {0x2010, NULL}, {0x2640, NULL},
    };
    static const WCHAR signs[] = {'-', 'A', '-', 'A', 0}, kana[] = {0xFF6B, 'A', 0x3041, 0xFF6B, 0};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    SetBkMode(dc, 1);
    put("none");
    with(signs, "", 0);
    put("\r\nunnamed");
    fresh();
    tagged(listed("OS/2"), "OS/~");
    joined(signs, sizeof(FONT_OS2));
    fresh();
    tagged(listed("OS/2"), "OS/~");
    joined(kana, sizeof(FONT_OS2));
    for (i = 0; i < (int)(sizeof(KINDS) / sizeof(KINDS[0])); i++) {
        WCHAR last[COUNT + 1] = {'-', 'A', '-', 0, 0}, between[COUNT + 1] = {0xFF6B, 0, 0xFF6B, 'A', 0};
        last[3] = between[1] = KINDS[i].unit;
        put("\r\nunit ");
        number(KINDS[i].unit);
        with(last, "latn", 1);
        if (KINDS[i].tags != NULL) with(last, KINDS[i].tags, 2);
        else with(between, "kana", 1);
    }
    put("\r\n");
    ExitProcess(42);
}
