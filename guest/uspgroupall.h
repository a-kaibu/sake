/*
 * ScriptStringOut が、重なる字の濃さをどの切れ端の間で足し合わせるかを読むゲスト (`uspgroup.c`・`uspgroupg.c`・`uspgroupk.c`・`uspgroupp.c`・`uspgroupu.c`) の共通の部分。
 *
 * 文字列を詰めて描いた画素を、同じグリフを ExtTextOutW で幾つかに分けて描いた画素と比べ、等しくなる分け方を全て書く。
 * 分け方の番号は、k 文字目と k + 1 文字目の間で分けるときに k 番目のビットが立つ数 (0 は一度に描く)。
 */
#ifndef SAKE_GUEST_USPGROUPALL_H
#define SAKE_GUEST_USPGROUPALL_H

#include "uspface.h"

#define COUNT 4
/* 読む文字列の番号の範囲。面によって二つのゲストに分ける。 */
#ifndef TEXTS_FROM
#define TEXTS_FROM 0
#endif
#ifndef TEXTS_TO
#define TEXTS_TO 12
#endif

static DWORD drawn_bits[WIDE * TALL];

static BOOL same(void) {
    int i;
    for (i = 0; i < WIDE * TALL; i++) {
        if (bits[i] != drawn_bits[i]) return FALSE;
    }
    return TRUE;
}

/* 分け方 `cuts` で描く。 */
static void split(const WORD *line, const int *wide, int cuts) {
    int first = 0, left = 5, right = 5, i;
    ground();
    for (i = 0; i < COUNT; i++) {
        right += wide[i];
        if (i == COUNT - 1 || (cuts >> i & 1)) {
            ExtTextOutW(dc, left, 4, 0x10, NULL, (const WCHAR *)line + first, i + 1 - first, wide + first);
            first = i + 1;
            left = right;
        }
    }
}

static void grouped(const WCHAR *text, int width) {
    static int wide[ROOM];
    static WORD line[COUNT];
    void *string = NULL;
    int i, cuts;
    ScriptStringAnalyse(dc, text, COUNT, ROOM, -1, 0x88, width, NULL, NULL, NULL, NULL, NULL, &string);
    ScriptStringGetLogicalWidths(string, wide);
    GetGlyphIndicesW(dc, text, COUNT, line, 0);
    ground();
    ScriptStringOut(string, 5, 4, 0, NULL, 0, 0, 0);
    for (i = 0; i < WIDE * TALL; i++) drawn_bits[i] = bits[i];
    ScriptStringFree(&string);
    put(" ");
    number(width);
    put(":");
    for (cuts = 0; cuts < 1 << (COUNT - 1); cuts++) {
        split(line, wide, cuts);
        if (same()) {
            put(" ");
            number(cuts);
        }
    }
    put("\r\n");
}

static void drawn(const struct shown *font) {
    static const WCHAR texts[][COUNT + 1] = {
        {'A', 'b', '-', 'C', 0}, {'A', 'b', 'C', 'd', 0}, {'A', '-', 'b', 'C', 0}, {'A', '1', 'b', 'C', 0}, {'1', '-', '2', 'A', 0},
        {'A', ' ', 'b', 'C', 0}, {'A', 'A', 'A', 'A', 0}, {'-', 'A', '-', 'A', 0},
        {'A', 0x3042, ' ', 'f', 0}, {0x3042, 0x3044, 'A', 'b', 0}, {'A', 0x3042, '-', 'f', 0}, {0x3042, '-', 0x3044, 'A', 0},
    };
    static const int WIDTHS[] = {12, 25, 34};
    int i, w;
    SetBkMode(dc, 1);
    for (i = TEXTS_FROM; i < (font->face[0] == 'M' ? TEXTS_TO : 8); i++) {
        int k;
        found = 0;
        ScriptItemize(texts[i], COUNT, ROOM - 1, NULL, NULL, items, &found);
        put("text");
        for (k = 0; k < COUNT; k++) {
            put(" ");
            number(texts[i][k]);
        }
        put(" from");
        for (k = 0; k < found; k++) {
            put(" ");
            number(items[k].at);
        }
        put("\r\n");
        for (w = 0; w < 3; w++) grouped(texts[i], WIDTHS[w]);
    }
    SetBkMode(dc, 2);
}

#endif
