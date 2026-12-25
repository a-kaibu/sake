/*
 * DirectWrite の下線の、太さと位置の平均の取り方と、画素への揃え方。
 *
 * - averaged: 大きさの違う範囲を、効果・地域・下線の途切れが分けるときの太さと位置。
 * - small: 小さい字の下線の位置。
 * - scaled・moved: 画素の数と変換を変えたときの線の位置。
 * - justified: 広げる余りの無い両端揃えの文。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlined.h"

/* 三字ずつ大きさ 24・16・8 の後に 16 が続く文。 */
static void *stepped(void) {
    static const DWORD SIZES[] = {0x41c00000u, 0x41800000u, 0x41000000u};
    void *layout = lined_layout(&SAMPLES[13], 0x447a0000u, 0, 12);
    DWORD i;
    for (i = 0; i < COUNT(SIZES); i++) {
        SLOT(layout, 35, RANGEDFN)(layout, SIZES[i], i * 3, 3);
    }
    return layout;
}
static void averaged(void) {
    void *layout = stepped();
    draw("averaged", layout, 0, 0);
    SLOT(layout, 38, EFFECTFN)(layout, (void *)&effects[0], 3, 5);
    drop("averaged effect", layout);
    layout = stepped();
    SLOT(layout, 41, NAMEDFN)(layout, JAPANESE, 2, 5);
    drop("averaged locale", layout);
    layout = stepped();
    SLOT(layout, 36, RANGEDFN)(layout, 0, 4, 1);
    drop("averaged gap", layout);
}
static void small(void) {
    static const DWORD SIZES[] = {0x40000000u, 0x40400000u, 0x40800000u, 0x40a00000u, 0x40c00000u, 0x40e00000u, 0x41b00000u, 0x41c00000u};
    DWORD i;
    for (i = 0; i < COUNT(SIZES); i++) {
        void *layout = laid(&SAMPLES[2], 0x447a0000u, SIZES[i]);
        SLOT(layout, 36, RANGEDFN)(layout, 1, 0, 5);
        drop("small", layout);
    }
}
static void placed(void) {
    static const DWORD SCALES[] = {0x3f000000u, 0x3fa00000u, 0x3fc00000u, 0x40000000u, 0, F_NEG_ONE};
    static const DWORD MATRICES[][6] = {
        {0x40000000u, 0, 0, 0x40000000u, 0, 0x3f000000u},
        {F_ONE, 0, 0, F_NEG_ONE, 0, 0x3e99999au},
        {0, F_ONE, F_NEG_ONE, 0, 0x3e800000u, 0},
        {0, 0x40400000u, 0x40400000u, 0, 0x3e800000u, 0},
        {F_ONE, 0, 0x3f000000u, F_ONE, 0, 0},
        {F_ONE, 0x3f000000u, 0, F_ONE, 0, 0},
        {F_ONE, 0, F_ONE, 0, 0x3e800000u, 0},
        {0, F_ONE, F_ONE, F_ONE, 0, 0x3e800000u},
        {0, F_ONE, 0, F_ONE, 0, 0x3e800000u},
        {F_ONE, 0, 0, 0x3f99999au, 0, 0},
    };
    void *layout = lined_layout(&SAMPLES[2], 0x447a0000u, 0, 5);
    DWORD i, k;
    for (i = 0; i < COUNT(SCALES); i++) {
        pixels_per_dip = SCALES[i];
        draw("scaled", layout, 0, 0x3f333333u);
    }
    pixels_per_dip = F_ONE;
    for (i = 0; i < COUNT(MATRICES); i++) {
        for (k = 0; k < 6; k++) {
            transform[k] = MATRICES[i][k];
        }
        draw("moved", layout, 0, 0x3f333333u);
    }
    for (k = 0; k < 6; k++) {
        transform[k] = k == 0 || k == 3 ? F_ONE : 0;
    }
    release(layout);
}
static void justified(void) {
    void *layout = lined_layout(&SAMPLES[2], 0x447a0000u, 0, 5);
    SLOT(layout, 3, SETFN)(layout, 3);
    drop("justified", layout);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwruled");
    renderer = LINED;
    averaged();
    small();
    placed();
    justified();
    put("dwruled: done\r\n");
    ExitProcess(42);
}
