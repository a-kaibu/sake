/* ゲストの作った源の上の形式の変換器のゲストが使う関数。 */
#pragma once

static inline void facts(void *made, void *palette) {
    UINT w, h;
    GUID got;
    DWORD dpi[4] = {0, 0, 0, 0};
    put(" ");
    told("size", CALL2(made, GET_SIZE, &w, &h));
    told("format", CALL1(made, GET_FORMAT, &got));
    told("resolution", CALL2(made, GET_RESOLUTION, &dpi[0], &dpi[2]));
    if (palette != NULL) {
        told("palette", CALL1(made, COPY_PALETTE, palette));
    }
    ended();
}

static void *converted(const GUID *target, DWORD dither, void *palette, DWORD high_word, DWORD kind, HRESULT *hr) {
    void *made = NULL;
    CALL1(wic, NEW_CONVERTER, &made);
    *hr = CALL7(made, INITIALIZE, &source, target, dither, palette, 0, high_word, kind);
    return made;
}

static const WICRECT part = {1, 2, 11, 6};
static const WICRECT low = {0, 5, 13, 2};
static const WICRECT next = {0, 7, 13, 2};

static inline void copies(void *made) {
    copied(made, NULL, 128, 4096);
    copied(made, &part, 64, 2048);
    copied(made, &low, 64, 2048);
    copied(made, &next, 64, 2048);
}

static void start(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    wic = factory();
    wide = 13;
    high = 19;
}
