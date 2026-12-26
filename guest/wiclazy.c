/* 初めて使うときに全て写すビットマップ (CreateBitmapFromSource の 1 の作り方) の、大きさ・解像度・パレット・源の失敗・NULL の引数。 */
#include "wicsource.h"

static void said(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    number(value);
}

static void *lazy(DWORD option) {
    void *made = NULL;
    put(" option="); number(option);
    told("made", CALL3(wic, NEW_BITMAP_SOURCE, &source, option, &made));
    said("refs", refs);
    return made;
}

static void use(void *made) {
    { WICRECT full = {0, 0, WIDE, HIGH}; copied(made, &full, 100, 4096); }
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

void entry(void) {
    static const DWORD kinds[] = {F_GRAY8, F_IDX4};
    static const DWORD stages[] = {QUERIED, SIZED, FORMATTED, RESOLVED, COLORED, COPIED};
    DWORD i, k, step;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    wic = factory();
    for (i = 0; i < 2; i++) {
        void *made, *palette = NULL;
        DWORD w = 0, h = 0, x[2] = {0, 0}, y[2] = {0, 0};
        start(kinds[i]);
        put("getters"); made = lazy(1);
        told("size", CALL2(made, GET_SIZE, &w, &h)); said("w", w); said("h", h);
        told("resolution", CALL2(made, GET_RESOLUTION, x, y)); put(" "); put_hex(x[1]); put(" "); put_hex(y[1]);
        told("size-null", CALL2(made, GET_SIZE, NULL, &h));
        CALL1(wic, NEW_PALETTE, &palette);
        told("palette", CALL1(made, COPY_PALETTE, palette));
        said("refs", refs);
        ended();
        use(made);
        use(made);
        put("after"); told("size", CALL2(made, GET_SIZE, &w, &h)); told("resolution", CALL2(made, GET_RESOLUTION, x, y)); told("palette", CALL1(made, COPY_PALETTE, palette)); said("refs", refs); ended();
        RELEASE(palette); RELEASE(made); put(" freed"); said("refs", refs); ended();
        /* 写す矩形の外は、写す前に断るか */
        start(kinds[i]);
        put("outside"); made = lazy(1);
        { WICRECT far = {100, 0, 1, 1}; copied(made, &far, 100, 4096); }
        copied(made, NULL, 100, 4096);
        { WICRECT full = {0, 0, WIDE, HIGH}; copied(made, &full, 1, 4096); copied(made, &full, 100, 1); }
        RELEASE(made); put(" freed"); said("refs", refs); ended();
        for (step = 0; step < 6; step++) {
            start(kinds[i]);
            put("fail"); said("stage", stages[step]); made = lazy(1);
            ended();
            fail_at = stages[step];
            use(made);
            fail_at = NEVER;
            use(made);
            use(made);
            RELEASE(made); put(" freed"); said("refs", refs); ended();
        }
    }
    for (k = 0; k < 8; k++) {
        void *made, *lock = NULL;
        WICRECT full = {0, 0, WIDE, HIGH};
        start(F_GRAY8);
        put("null"); said("kind", k); made = lazy(1);
        if (k == 0) told("copy", CALL4(made, COPY_PIXELS, &full, 100, 4096, NULL));
        if (k == 1) told("lock", CALL3(made, LOCK, &full, 1, NULL));
        if (k == 2) told("lock", CALL3(made, LOCK, &full, 0, &lock));
        if (k == 3) told("palette", CALL1(made, COPY_PALETTE, NULL));
        if (k == 4) told("set", CALL1(made, SET_PALETTE, NULL));
        if (k == 5) told("format", CALL1(made, 4, NULL));
        if (k == 6) { fail_at = FORMATTED; { GUID g; told("format", CALL1(made, 4, &g)); } }
        if (k == 7) { RELEASE(made); made = NULL; fail_at = FORMATTED; told("made", CALL3(wic, NEW_BITMAP_SOURCE, &source, 1, &made)); }
        said("refs", refs);
        ended();
        if (made) { fail_at = NEVER; copied(made, &full, 100, 4096); RELEASE(made); }
        put(" freed"); said("refs", refs); ended();
    }
    RELEASE(wic);
    ExitProcess(42);
}
