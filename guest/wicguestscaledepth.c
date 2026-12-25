/*
 * ゲストの作った源の上の大きさの変換の測定: 索引と白黒の源の、補間と大きさごとの読み方。
 */
#include "wicscalesource.h"

static void modes(const DWORD *some, DWORD count) {
    DWORD i, mode, t;
    static const UINT sizes[][2] = {{7, 10}, {26, 38}, {13, 19}};
    for (i = 0; i < count; i++) {
        for (mode = 0; mode < 5; mode++) {
            for (t = 0; t < 3; t++) {
                UINT w = sizes[t][0], h = sizes[t][1];
                void *made = made_of(some[i], mode, w, h);
                part(made, 0, 0, (int)w, 3, 128);
                part(made, 0, 3, (int)w, 3, 128);
                part(made, 1, 2, 2, 2, 128);
                part(made, 1, 3, 2, 2, 128);
                part(made, 1, 3, 2, 2, 128);
                part(made, (int)w - 3, (int)h - 2, 3, 2, 128);
                part(made, 0, 0, (int)w, (int)h, w * 4 < 100 ? 100 : 104);
                gone(made);
            }
        }
    }
}

void entry(void) {
    static const DWORD narrow[] = {F_IDX8, F_BW};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    wic = factory();
    wide = WIDE;
    high = HIGH;
    modes(narrow, 2);
    RELEASE(wic);
    ExitProcess(42);
}
