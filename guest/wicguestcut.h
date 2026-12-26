#ifndef SAKE_GUEST_WICGUESTCUT_H
#define SAKE_GUEST_WICGUESTCUT_H
/* ゲストの作った源の色からパレットを選んで変える測定の、共通の関数。 */
#include "wicsource.h"


__attribute__((unused)) static void said(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    number(value);
}

__attribute__((unused)) static void start(DWORD format) {
    format_at = format;
    refs = 1;
    fail_at = NEVER;
    skipped = 0;
    wrote = 0;
    copies_left = 0;
    answer = ODD;
}

__attribute__((unused)) static void one(const char *name, DWORD to, DWORD dither, DWORD high_word, DWORD kind) {
    void *made = NULL, *palette = NULL;
    DWORD colors[256], got = 0, k, sum = 0;
    WICRECT part = {1, 2, 5, 3};
    put(name);
    CALL1(wic, NEW_CONVERTER, &made);
    told("in", CALL7(made, 8, &source, &formats[to].guid, dither, NULL, 0, high_word, kind));
    said("refs", refs);
    ended();
    CALL1(wic, NEW_PALETTE, &palette);
    told("palette", CALL1(made, 6, palette));
    CALL3(palette, PALETTE_COLORS, 256, colors, &got);
    for (k = 0; k < got; k++) sum = sum * 31 + colors[k];
    said("got", got);
    said("sum", sum);
    ended();
    copied(made, &part, 100, 4096);
    RELEASE(palette);
    RELEASE(made);
    put(" freed");
    said("refs", refs);
    ended();
}

static void opened(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    wic = factory();
    wide = WIDE;
    high = HIGH;
}

#endif
