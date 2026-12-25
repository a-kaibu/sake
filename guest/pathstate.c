/*
 * 世界の変換を使った DC が GM_COMPATIBLE に戻った後の、記録した図形の箱。行の書き方と写像の番号は pathmap.h。
 *
 * 印の前半は DC の状態。
 *   advanced: GM_ADVANCED のまま、世界の変換は一度も置いていない。
 *   same:     恒等の世界の変換だけを SetWorldTransform で置いて、GM_COMPATIBLE に戻した。
 *   reset:    回転を置いてから ModifyWorldTransform の MWT_IDENTITY で戻し、GM_COMPATIBLE に戻した。
 *   times:    恒等を ModifyWorldTransform の MWT_LEFTMULTIPLY で掛けて、GM_COMPATIBLE に戻した。
 *   saved:    回転を置く前に SaveDC し、置いてから RestoreDC した。
 *   kept:     世界の変換 (写像の番号) を置いたまま GM_COMPATIBLE に戻した。
 * 後半の「.pen」は既定のペン、「.bare」は PS_NULL のペン。
 */
#include "pathmap.h"

IMPORT BOOL WINAPI ModifyWorldTransform(HDC dc, const void *xform, DWORD how);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int saved);

static HDC state(LONG which) {
    HDC dc = canvas(32);
    if (which == 4) {
        SaveDC(dc);
    }
    SetGraphicsMode(dc, 2);
    if (which == 1) {
        SetWorldTransform(dc, worlds[7]);
    } else if (which == 2) {
        SetWorldTransform(dc, worlds[1]);
        ModifyWorldTransform(dc, NULL, 1);
    } else if (which == 3) {
        ModifyWorldTransform(dc, worlds[7], 2);
    } else if (which == 4) {
        SetWorldTransform(dc, worlds[1]);
        RestoreDC(dc, -1);
    }
    if (which > 0) {
        SetGraphicsMode(dc, 1);
    }
    return dc;
}

static void kinds(HDC dc, const char *tag, LONG map) {
    LONG kind, turn;
    for (kind = 5; kind < 13; kind++) {
        for (turn = 0; turn < 2; turn++) {
            traced(dc, tag, map, kind, turn);
        }
    }
}

static void pair(LONG which, const char *with, const char *without) {
    HDC dc = state(which);
    kinds(dc, with, 16);
    kinds(dc, with, 4);
    kinds(dc, with, 5);
    dc = state(which);
    SelectObject(dc, GetStockObject(8));
    kinds(dc, without, 16);
    kinds(dc, without, 4);
    kinds(dc, without, 5);
}

/* 世界の変換 map を置いたままの DC に、GM_COMPATIBLE で記録する。 */
static void kept(LONG map, LONG bare) {
    LONG kind, turn;
    HDC dc = canvas(32);
    if (bare) {
        SelectObject(dc, GetStockObject(8));
    }
    for (kind = 0; kind < 13; kind++) {
        for (turn = 0; turn < 2; turn++) {
            BOOL ok;
            SetGraphicsMode(dc, 2);
            SetWorldTransform(dc, worlds[map]);
            SetGraphicsMode(dc, 1);
            SetArcDirection(dc, 1 + turn % 2);
            BeginPath(dc);
            ok = recorded(dc, kind);
            EndPath(dc);
            SetGraphicsMode(dc, 2);
            SetWorldTransform(dc, worlds[7]);
            SetGraphicsMode(dc, 1);
            name(bare ? "kept.bare" : "kept.pen", map, kind, turn);
            ch('=');
            num(ok);
            ch(' ');
            list(sixteenths(dc));
            AbortPath(dc);
        }
    }
}

void entry(void) {
    LONG map;
    out = GetStdHandle((DWORD)-11);
    seed = 123u;
    pair(0, "advanced.pen", "advanced.bare");
    pair(1, "same.pen", "same.bare");
    pair(2, "reset.pen", "reset.bare");
    pair(3, "times.pen", "times.bare");
    pair(4, "saved.pen", "saved.bare");
    for (map = 0; map < 7; map++) {
        kept(map, 0);
        kept(map, 1);
    }
    ExitProcess(42);
}
