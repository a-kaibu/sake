/*
 * UTF-16 の文字列の描画 (ExtTextOutW と TextOutW) の選択肢・揃え・進みの列・現在の位置を、選んだ書体で一通り読む部分
 * (`textoutw.c`・`textoutg.c`・`textoutp.c`)。
 */
#include "textout.h"

static const WCHAR kana[] = {'A', 0x3042, 0xFF71, 0x4E9C, 0};

static void drawn(const struct shown *font) {
    const WCHAR *const text = font->face[0] == 'M' ? kana : plain;
    const UINT count = 4;
    static const RECT rect = {10, 6, 60, 30}, turned = {60, 30, 10, 6};
    static const int steps[] = {20, 5, 0, 30, 9, 7, 8, 1, 4, 2};
    static const int pairs[] = {20, 3, 5, 0, 12, -4, 30, 6, 9, 1};
    static WORD glyphs[8];
    UINT i;
    DRAW("plain", ExtTextOutW(dc, 5, 4, 0, NULL, text, count, NULL));
    DRAW("textout", TextOutW(dc, 5, 4, text, (int)count));
    DRAW("opaque", ExtTextOutW(dc, 5, 4, 2, &rect, text, count, NULL));
    DRAW("clipped", ExtTextOutW(dc, 5, 4, 4, &rect, text, count, NULL));
    DRAW("both", ExtTextOutW(dc, 5, 4, 6, &rect, text, count, NULL));
    DRAW("turned", ExtTextOutW(dc, 5, 4, 6, &turned, text, count, NULL));
    DRAW("rect.unused", ExtTextOutW(dc, 5, 4, 0, &rect, text, count, NULL));
    DRAW("steps", ExtTextOutW(dc, 5, 4, 0, NULL, text, count, steps));
    DRAW("steps.opaque", ExtTextOutW(dc, 5, 4, 2, &rect, text, count, steps));
    DRAW("pairs", ExtTextOutW(dc, 5, 4, 0x2000, NULL, text, count, pairs));
    DRAW("opaque.empty", ExtTextOutW(dc, 5, 4, 2, &rect, text, 0, NULL));
    DRAW("opaque.null", ExtTextOutW(dc, 5, 4, 2, &rect, NULL, 0, NULL));
    DRAW("opaque.no.rect", ExtTextOutW(dc, 5, 4, 2, NULL, text, count, NULL));
    DRAW("clipped.no.rect", ExtTextOutW(dc, 5, 4, 4, NULL, text, count, NULL));
    DRAW("empty", ExtTextOutW(dc, 5, 4, 0, NULL, text, 0, NULL));
    DRAW("null", ExtTextOutW(dc, 5, 4, 0, NULL, NULL, 0, NULL));
    DRAW("null.counted", ExtTextOutW(dc, 5, 4, 0, NULL, NULL, 2, NULL));
    DRAW("textout.empty", TextOutW(dc, 5, 4, text, 0));
    DRAW("textout.null", TextOutW(dc, 5, 4, NULL, 0));
    for (i = 0; i < 5; i++) {
        static const UINT options[] = {0x400, 0x800, 0x1000, 0x10000, 0x1};
        put_hex(options[i]);
        put(" ");
        DRAW("option", ExtTextOutW(dc, 5, 4, options[i], NULL, text, count, NULL));
    }
    GetGlyphIndicesW(dc, text, (int)count, glyphs, 0);
    DRAW("glyphs", ExtTextOutW(dc, 5, 4, 0x10, NULL, glyphs, count, NULL));
    DRAW("glyphs.both", ExtTextOutW(dc, 5, 4, 0x16, &rect, glyphs, count, steps));
    /* 埋め込みのビットマップの大きさの MS ゴシックでは、面に無い番号のグリフ (番号 0) に像が無い。 */
    if (font->face[0] != 'M' || font->height < -22) {
        glyphs[1] = 0xFFFF;
        DRAW("glyphs.beyond", ExtTextOutW(dc, 5, 4, 0x10, NULL, glyphs, count, NULL));
    }
    SetTextAlign(dc, 6 | 24);
    DRAW("center.baseline", ExtTextOutW(dc, 60, 30, 0, NULL, text, count, NULL));
    SetTextAlign(dc, 1);
    MoveToEx(dc, 7, 9, NULL);
    DRAW("current", ExtTextOutW(dc, 50, 4, 0, NULL, text, count, NULL));
    where();
    DRAW("current.steps", ExtTextOutW(dc, 50, 4, 0, NULL, text, count, steps));
    where();
    SetTextAlign(dc, 3);
    MoveToEx(dc, 100, 9, NULL);
    DRAW("current.right", ExtTextOutW(dc, 50, 4, 0, NULL, text, count, NULL));
    where();
    SetTextAlign(dc, 0);
    SetTextCharacterExtra(dc, 3);
    DRAW("extra", ExtTextOutW(dc, 5, 4, 0, NULL, text, count, NULL));
    DRAW("extra.steps", ExtTextOutW(dc, 5, 4, 0, NULL, text, count, steps));
    SetTextCharacterExtra(dc, 0);
    SetBkMode(dc, 1);
    DRAW("transparent", ExtTextOutW(dc, 5, 4, 0, NULL, text, count, NULL));
    DRAW("transparent.both", ExtTextOutW(dc, 5, 4, 6, &rect, text, count, NULL));
    SetBkMode(dc, 2);
}
