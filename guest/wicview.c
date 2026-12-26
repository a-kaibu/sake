/* 毎回源を読むビットマップ (CreateBitmapFromSource の 0 の作り方) の据え付けと写しの測定。 */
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

static void *held;
static void locking(void *made, const WICRECT *rect, DWORD flags) {
    void *lock = NULL;
    UINT stride = 0, size = 0;
    unsigned char *at = NULL;
    told("lock", CALL3(made, LOCK, rect, flags, &lock));
    said("refs", refs);
    if (lock) {
        CALL1(lock, LOCK_STRIDE, &stride);
        CALL2(lock, LOCK_DATA, &size, &at);
        said("stride", stride);
        said("bytes", size);
        put(" first=");
        put_hex(at[0]);
        held = lock;
    }
}

static void unlock(void) {
    if (held) { RELEASE(held); held = NULL; }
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
        put("getters"); made = lazy(0);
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
        put("outside"); made = lazy(0);
        { WICRECT far = {100, 0, 1, 1}; copied(made, &far, 100, 4096); }
        copied(made, NULL, 100, 4096);
        { WICRECT full = {0, 0, WIDE, HIGH}; copied(made, &full, 1, 4096); copied(made, &full, 100, 1); }
        RELEASE(made); put(" freed"); said("refs", refs); ended();
        for (step = 0; step < 6; step++) {
            start(kinds[i]);
            put("fail"); said("stage", stages[step]); made = lazy(0);
            ended();
            fail_at = stages[step];
            use(made);
            fail_at = NEVER;
            use(made);
            use(made);
            RELEASE(made); put(" freed"); said("refs", refs); ended();
        }
    }
    for (i = 0; i < 2; i++) for (k = 0; k < 14; k++) {
        void *made, *first = NULL;
        WICRECT full = {0, 0, WIDE, HIGH}, part = {1, 2, 4, 3}, outside = {12, 0, 4, 3}, empty = {0, 0, 0, 3}, far = {0, 0, 30, 3}, negative = {-1, 0, 4, 3};
        start(kinds[i]);
        held = NULL;
        put("view"); said("kind", k); made = lazy(0);
        if (k == 0) locking(made, &part, 1);
        if (k == 1) locking(made, &outside, 1);
        if (k == 2) locking(made, &empty, 1);
        if (k == 3) locking(made, &far, 1);
        if (k == 4) locking(made, &negative, 1);
        if (k == 5) locking(made, &part, 0);
        if (k == 6) told("lock", CALL3(made, LOCK, &part, 1, NULL));
        if (k == 7) { locking(made, &part, 1); first = held; held = NULL; locking(made, &part, 1); unlock(); held = first; }
        if (k == 8) { locking(made, &part, 2); first = held; held = NULL; locking(made, &part, 1); unlock(); copied(made, &part, 100, 4096); held = first; }
        if (k == 9) { locking(made, &part, 1); first = held; held = NULL; locking(made, &part, 2); unlock(); held = first; }
        if (k == 10) { fail_at = COPIED; locking(made, &part, 2); fail_at = NEVER; locking(made, &part, 2); }
        if (k == 11) told("copy", CALL4(made, COPY_PIXELS, &part, 100, 4096, NULL));
        if (k == 12) { told("set", CALL1(made, SET_PALETTE, NULL)); }
        if (k == 13) { DWORD x[2], y[2]; told("set", CALL4(made, 10, 0, 0x40000000, 0, 0x40100000)); told("resolution", CALL2(made, GET_RESOLUTION, x, y)); put(" "); put_hex(x[1]); put(" "); put_hex(y[1]); }
        said("refs", refs);
        ended();
        unlock();
        copied(made, &full, 100, 4096);
        RELEASE(made);
        put(" freed"); said("refs", refs); ended();
    }
    RELEASE(wic);
    ExitProcess(42);
}
