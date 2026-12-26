#ifndef SAKE_GUEST_WICSTACK_H
#define SAKE_GUEST_WICSTACK_H
/* ゲストの作った源の上の物の上に、切り抜き・向き・大きさ・形式の変換・写しを重ねたときの測定。 */
#include "wicsource.h"

static void said(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    number(value);
}

static void start(DWORD format) {
    format_at = format;
    refs = 1;
    fail_at = NEVER;
    skipped = 0;
    wrote = 0;
    copies_left = 0;
    answer = ODD;
    wide = WIDE;
    high = HIGH;
}


static void *inner(DWORD kind) {
    void *made = NULL;
    WICRECT cut = {1, 2, 9, 11};
    if (kind == 0) { CALL1(wic, NEW_CLIPPER, &made); told("in", CALL2(made, 8, &source, &cut)); }
    if (kind == 1) { CALL1(wic, NEW_FLIP, &made); told("in", CALL2(made, 8, &source, 1)); }
    if (kind == 2) { CALL1(wic, NEW_FLIP, &made); told("in", CALL2(made, 8, &source, 8)); }
    if (kind == 3) { CALL1(wic, NEW_SCALER, &made); told("in", CALL4(made, 8, &source, 9, 11, 0)); }
    if (kind == 4) { CALL1(wic, NEW_CONVERTER, &made); told("in", CALL7(made, 8, &source, &formats[F_BGR24].guid, 0, NULL, 0, 0, 0)); }
    if (kind == 5) told("in", CALL3(wic, NEW_BITMAP_SOURCE, &source, 1, &made));
    if (kind == 6) told("in", CALL3(wic, NEW_BITMAP_SOURCE, &source, 0, &made));
    return made;
}

__attribute__((unused)) static void outer(DWORD kind, void *under) {
    void *made = NULL;
    UINT w = 0, h = 0;
    GUID format;
    WICRECT cut = {2, 1, 5, 6}, rect = {0, 0, 0, 0};
    if (kind == 0) { CALL1(wic, NEW_CLIPPER, &made); told("out", CALL2(made, 8, under, &cut)); }
    if (kind == 1) { CALL1(wic, NEW_FLIP, &made); told("out", CALL2(made, 8, under, 1)); }
    if (kind == 2) { CALL1(wic, NEW_SCALER, &made); told("out", CALL4(made, 8, under, 5, 4, 0)); }
    if (kind == 3) { CALL1(wic, NEW_CONVERTER, &made); told("out", CALL7(made, 8, under, &formats[F_BGRA].guid, 0, NULL, 0, 0, 0)); }
    if (kind == 4) told("out", CALL3(wic, NEW_BITMAP_SOURCE, under, 2, &made));
    if (kind == 5) { told("out", CALL3(wic, NEW_BITMAP_SOURCE, under, 0, &made)); said("same", made == under); }
    said("refs", refs);
    if (made) {
        told("size", CALL2(made, GET_SIZE, &w, &h));
        said("w", w);
        said("h", h);
        told("format", CALL1(made, 4, &format));
        put(" ");
        put_format(&format);
        rect.w = (int)w;
        rect.h = (int)h;
        ended();
        copied(made, &rect, 100, 4096);
        RELEASE(made);
    } else {
        ended();
    }
}

__attribute__((unused)) static void stacked(DWORD from, DWORD to) {
    DWORD i, o;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    wic = factory();
    for (i = from; i < to; i++) for (o = 0; o < 6; o++) {
        void *under;
        start(F_GRAY8);
        put("over"); said("inner", i); said("outer", o);
        under = inner(i);
        said("refs", refs);
        outer(o, under);
        put(" then"); said("refs", refs);
        if (under) RELEASE(under);
        put(" freed"); said("refs", refs); ended();
    }
    RELEASE(wic);
}

#endif
