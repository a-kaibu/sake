/* 重ねた源の上の、色からのパレット作成と矩形の写しの測定。内側の物は `guest/wicstack.h`。 */
#include "wicstack.h"

static void stacked_more(void) {
    DWORD i, o;
    for (i = 0; i < 7; i++) for (o = 0; o < 2; o++) {
        void *under, *made = NULL;
        UINT w = 0, h = 0, got = 0, k, sum = 0;
        DWORD colors[256];
        WICRECT all = {0, 0, 0, 0};
        start(F_GRAY8);
        put("more"); said("inner", i); said("outer", o);
        under = inner(i);
        if (o == 0) {
            CALL1(wic, NEW_PALETTE, &made);
            told("out", CALL3(made, PALETTE_BITMAP, under, 16, 0));
            CALL3(made, PALETTE_COLORS, 256, colors, &got);
            for (k = 0; k < got; k++) sum = sum * 31 + colors[k];
            said("got", got); said("sum", sum); ended();
        } else {
            told("out", CALL6(wic, NEW_BITMAP_RECT, under, 2, 1, 5, 4, &made));
            if (made) {
                told("size", CALL2(made, GET_SIZE, &w, &h));
                said("w", w); said("h", h);
                all.w = (int)w; all.h = (int)h;
                ended();
                copied(made, &all, 100, 4096);
            } else ended();
        }
        if (made) RELEASE(made);
        if (under) RELEASE(under);
        put(" freed"); said("refs", refs); ended();
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    wic = factory();
    stacked_more();
    RELEASE(wic);
    ExitProcess(42);
}
