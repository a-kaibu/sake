/* 向きを変えた写しを持つ源の上の大きさの変換の、大きさと形式ごとの呼び出し (CI の windows-2025 で測った)。 */
#include "wicshrunk.h"

static void scaled(const char *name, DWORD format, DWORD w, DWORD h, DWORD mode) {
    void *made = NULL;
    UINT a = 0, b = 0;
    GUID got;
    static const WICRECT part = {1, 2, 3, 2};
    put(name); said("fmt", format); said("w", w); said("h", h); said("mode", mode);
    CALL1(wic, NEW_SCALER, &made);
    told("in", CALL4(made, 8, &source, w, h, mode));
    said("refs", refs);
    ended();
    put("  got");
    told("size", CALL2(made, GET_SIZE, &a, &b)); said("w", a); said("h", b);
    told("format", CALL1(made, 4, &got)); put(" "); if (got.data1) put_format(&got);
    ended();
    {
        WICRECT all = {0, 0, 0, 0};
        all.w = (int)w; all.h = (int)h;
        copied(made, &all, 100, 4096);
        copied(made, &part, 100, 4096);
    }
    RELEASE(made);
    put(" freed"); said("refs", refs); ended();
}

static void direct(void) {
    void *made = NULL, *palette = NULL;
    UINT b = 0;
    DWORD dpi[4] = {0, 0, 0, 0};
    GUID got;
    static const WICRECT part = {1, 2, 3, 2}, outside = {6, 9, 4, 4}, negative = {0, 0, -1, 2};
    fresh(F_BGR24, 1);
    put("direct");
    CALL1(wic, NEW_PALETTE, &palette);
    CALL1(wic, NEW_SCALER, &made);
    told("in", CALL4(made, 8, &source, 7, 10, 1));
    ended();
    put("res"); told("resolution", CALL2(made, 5, &dpi[0], &dpi[2])); said("x", dpi[1]); said("y", dpi[3]); ended();
    put("resnull"); told("resolution", CALL2(made, 5, NULL, &dpi[2])); ended();
    put("pal"); told("palette", CALL1(made, 6, palette)); ended();
    put("palnull"); told("palette", CALL1(made, 6, NULL)); ended();
    put("sizenull"); told("size", CALL2(made, GET_SIZE, NULL, &b)); ended();
    put("fmtnull"); told("format", CALL1(made, 4, NULL)); ended();
    put("nullrect"); copied(made, NULL, 100, 4096);
    put("outside"); copied(made, &outside, 100, 4096);
    put("negative"); copied(made, &negative, 100, 4096);
    put("narrow"); copied(made, &part, 1, 4096);
    put("short"); copied(made, &part, 100, 3);
    put("nullout"); told("copy", CALL4(made, COPY_PIXELS, &part, 100, 4096, NULL)); ended();
    put("fmtfail"); fail_at = FORMATTED; copied(made, &part, 100, 4096); fail_at = NEVER;
    format_at = F_BGRA;
    put("changed"); copied(made, &part, 100, 4096);
    put("changedfmt"); told("format", CALL1(made, 4, &got)); put(" "); put_format(&got); ended();
    format_at = F_BGR24;
    RELEASE(made);
    put(" freed"); said("refs", refs); ended();
    RELEASE(palette);
}

void entry(void) {
    static const DWORD kinds[] = {F_BGR24, F_GRAY8, F_BGRA, F_BGR565};
    DWORD k, s;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source2_table;
    transform.table = transform_table;
    wic = factory();
    wide = WIDE;
    high = HIGH;
    for (k = 0; k < 4; k++) {
        for (s = 0; s < 2; s++) {
            fresh(kinds[k], s);
            scaled("down", kinds[k], 5, 8, 0);
        }
    }
    for (s = 0; s < 2; s++) {
        fresh(F_BGR24, s);
        scaled("same", F_BGR24, 13, 19, 1);
        fresh(F_BGR24, s);
        scaled("up", F_BGR24, 20, 30, 1);
        fresh(F_BGR24, s);
        scaled("half", F_BGR24, 7, 10, 2);
    }
    direct();
    RELEASE(wic);
    ExitProcess(42);
}
