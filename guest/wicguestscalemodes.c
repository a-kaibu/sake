/*
 * ゲストの作った源の上の大きさの変換の測定: 補間と大きさごとの読み方と、写しの途中の失敗。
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

/* 途中の行で断った後の同じ物の写しは、ここでは測らない (Windows の残す行が補間ごとに違う)。初めの行で断った後は写し直す。 */
static void broken_copying(void) {
    DWORD mode, k, again;
    answer = ODD;
    for (mode = 0; mode < 5; mode++) {
        for (k = 0; k < 6; k++) {
            for (again = 0; again < (k == 0 ? 2u : 1u); again++) {
                void *made;
                put("copy fail ");
                number(k);
                put(" ");
                made = made_of(F_BGR24, mode, 7, 10);
                fail_at = COPIED;
                copies_left = k;
                part(made, 0, 0, 7, 10, 100);
                fail_at = NEVER;
                if (k == 0) {
                    if (again) {
                        part(made, 0, 1, 7, 9, 100);
                    } else {
                        part(made, 0, 0, 7, 10, 100);
                    }
                }
                gone(made);
            }
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    wic = factory();
    wide = WIDE;
    high = HIGH;
    static const DWORD colored[] = {F_BGR24};
    modes(colored, 1);
    broken_copying();
    RELEASE(wic);
    ExitProcess(42);
}
