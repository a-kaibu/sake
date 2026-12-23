/*
 * 文字列の描画の、文字ごとの進みの列 (狭い進み・負の進み・縦の進み) と文字の間隔の組が決める画素と現在の位置を、ExtTextOutW と ExtTextOutA で一通り読む部分
 * (`textpace.c` と `textpaceb.c`)。
 */
#include "textout.h"

static const int narrow[] = {5, 3, 2, 1}, back[] = {20, -10, 3, 4}, final[] = {9, 8, 7, -30};
static const int rising[] = {9, 3, 8, 2, 7, 1, 6, 5}, falling[] = {9, -3, -4, -2, 7, 0, 2, -5};

static void placed(UINT align, const char *name, UINT options, const char *text, const int *steps) {
    SetTextAlign(dc, align);
    MoveToEx(dc, 40, 6, NULL);
    DRAW(name, ExtTextOutA(dc, 40, 6, options, NULL, text, 4, steps));
    if (align & 1) {
        where();
    }
    SetTextAlign(dc, 0);
}

static void paced(const struct shown *font) {
    static const RECT rect = {10, 6, 60, 30};
    const char *const bytes = "Ab0-";
    const WCHAR *const wide = plain;
    int i;
    (void)font;
    DRAW("plain", ExtTextOutA(dc, 30, 4, 0, NULL, bytes, 4, NULL));
    DRAW("narrow.w", ExtTextOutW(dc, 30, 4, 0, NULL, wide, 4, narrow));
    DRAW("narrow", ExtTextOutA(dc, 30, 4, 0, NULL, bytes, 4, narrow));
    DRAW("back", ExtTextOutA(dc, 30, 4, 0, NULL, bytes, 4, back));
    DRAW("final", ExtTextOutA(dc, 30, 4, 0, NULL, bytes, 4, final));
    DRAW("both", ExtTextOutA(dc, 30, 4, 6, &rect, bytes, 4, back));
    DRAW("rising", ExtTextOutA(dc, 30, 6, 0x2000, NULL, bytes, 4, rising));
    DRAW("falling", ExtTextOutA(dc, 30, 6, 0x2000, NULL, bytes, 4, falling));
    DRAW("falling.w", ExtTextOutW(dc, 30, 6, 0x2000, NULL, wide, 4, falling));
    DRAW("pairs.none", ExtTextOutA(dc, 30, 6, 0x2000, NULL, bytes, 4, NULL));
    DRAW("pairs.none.empty", ExtTextOutA(dc, 30, 6, 0x2002, &rect, bytes, 0, NULL));
    DRAW("one", ExtTextOutA(dc, 30, 6, 0x2000, NULL, bytes, 1, rising));
    placed(2, "right", 0, bytes, back);
    placed(6 | 8, "center.bottom", 0, bytes, final);
    placed(2 | 24, "right.pairs", 0x2000, bytes, rising);
    placed(6, "center.pairs", 0x2000, bytes, falling);
    SetTextAlign(dc, 6);
    for (i = 1; i < 4; i++) {
        static const int lefts[] = {-9, 6, 0};
        DRAW("center", ExtTextOutA(dc, 40, 6, 0, NULL, bytes, (UINT)i, NULL));
        DRAW("center.left", ExtTextOutA(dc, 40, 6, 0, NULL, bytes, (UINT)i, lefts));
    }
    SetTextAlign(dc, 0);
    placed(1, "current", 0, bytes, back);
    placed(1, "current.pairs", 0x2000, bytes, rising);
    placed(3, "current.right.pairs", 0x2000, bytes, rising);
    SetTextCharacterExtra(dc, 3);
    DRAW("extra", ExtTextOutA(dc, 30, 6, 0, NULL, bytes, 4, NULL));
    DRAW("extra.steps", ExtTextOutA(dc, 30, 6, 0, NULL, bytes, 4, narrow));
    DRAW("extra.pairs", ExtTextOutA(dc, 30, 6, 0x2000, NULL, bytes, 4, rising));
    SetTextCharacterExtra(dc, -4);
    DRAW("less", ExtTextOutA(dc, 30, 6, 0, NULL, bytes, 4, NULL));
    DRAW("less.steps", ExtTextOutA(dc, 30, 6, 0, NULL, bytes, 4, narrow));
    SetTextCharacterExtra(dc, -40);
    DRAW("least", ExtTextOutA(dc, 30, 6, 0, NULL, bytes, 4, NULL));
    DRAW("least.steps", ExtTextOutA(dc, 30, 6, 0, NULL, bytes, 4, back));
    for (i = 0; i < 6; i++) {
        static const int less[] = {-7, -8, -10, -13, -15, -18};
        SetTextCharacterExtra(dc, less[i]);
        DRAW("lesser", ExtTextOutA(dc, 30, 6, 0, NULL, bytes, 4, NULL));
    }
    SetTextCharacterExtra(dc, 0);
}
