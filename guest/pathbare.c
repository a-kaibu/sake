/*
 * ペンの有無と、DC の使われ方で変わる、記録した図形の箱。行の書き方と写像の番号は pathmap.h。
 *
 * 「fresh」は作ったばかりの DC、「mode」は GM_ADVANCED にして戻した DC、「world」は世界の変換も置いて恒等に戻してから GM_COMPATIBLE に戻した DC。
 * 「.pen」は既定のペン、「.bare」は PS_NULL のペン。
 */
#include "pathmap.h"

static void every(HDC dc, const char *tag, LONG first, LONG last) {
    LONG map, kind, turn;
    for (map = first; map <= last; map++) {
        for (kind = 5; kind < 13; kind++) {
            for (turn = 0; turn < 2; turn++) {
                traced(dc, tag, map, kind, turn);
            }
        }
    }
}

static HDC worn(LONG world) {
    HDC dc = canvas(32);
    SetGraphicsMode(dc, 2);
    if (world) {
        SetWorldTransform(dc, worlds[1]);
        SetWorldTransform(dc, worlds[7]);
    }
    SetGraphicsMode(dc, 1);
    return dc;
}

static void both(HDC pen, HDC bare, const char *with, const char *without) {
    every(pen, with, 16, 16);
    every(pen, with, 0, 7);
    SelectObject(bare, GetStockObject(8));
    every(bare, without, 16, 16);
    every(bare, without, 0, 7);
}

void entry(void) {
    HDC dc;
    out = GetStdHandle((DWORD)-11);
    seed = 77u;
    both(canvas(32), canvas(32), "fresh.pen", "fresh.bare");
    both(worn(0), worn(0), "mode.pen", "mode.bare");
    both(worn(1), worn(1), "world.pen", "world.bare");
    dc = canvas(32);
    SelectObject(dc, GetStockObject(8));
    every(dc, "bare", 8, 15);
    every(dc, "bare", 16, 16);
    every(dc, "bare", 0, 7);
    ExitProcess(42);
}
