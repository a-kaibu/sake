/*
 * DirectWrite の下線と取り消し線 (IDWriteTextLayout::Draw が渡す DWRITE_UNDERLINE・DWRITE_STRIKETHROUGH) の、範囲と寸法の決まり方。
 *
 * - sizes: 大きさの違う範囲を跨ぐ線。先が大きいときと後が大きいとき。
 * - split: 効果・地域・書体・太さ・字の間隔の境で、線が分かれるか。
 * - tails: 後ろの空白・タブ・改行・折り返しを含む線。
 * - turned: 右から読むレイアウトの線。conflict: 読む向きと行の進む向きの食い違うレイアウト。
 * - half: 画素の半分の揃え方。matrix・pixels: 変わった変換と倍率の揃え方。
 * - placed: 揃え方・行の間隔・画素への揃えと、線の位置。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlined.h"

static void sizes(void) {
    static const DWORD SIZES[][3] = {{0x41c00000u, 0x41800000u, 0x41800000u}, {0x41000000u, 0x41c00000u, 0x41800000u}, {0x41c00000u, 0x41000000u, 0x42000000u}, {0x41d00000u, 0x41500000u, 0x41980000u}};
    DWORD i, k;
    for (i = 0; i < COUNT(SIZES); i++) {
        void *layout = lined_layout(&SAMPLES[13], 0x447a0000u, 0, 9);
        for (k = 0; k < 3; k++) {
            SLOT(layout, 35, RANGEDFN)(layout, SIZES[i][k], k * 3, 3);
        }
        drop("sizes", layout);
    }
}
static void split(void) {
    void *layout = lined_layout(&SAMPLES[13], 0x447a0000u, 0, 12);
    SLOT(layout, 38, EFFECTFN)(layout, (void *)&effects[0], 2, 3);
    SLOT(layout, 38, EFFECTFN)(layout, (void *)&effects[1], 5, 3);
    draw("effect", layout, 0, 0);
    SLOT(layout, 36, RANGEDFN)(layout, 0, 6, 1);
    draw("holed", layout, 0, 0);
    release(layout);
    layout = lined_layout(&SAMPLES[13], 0x447a0000u, 0, 12);
    SLOT(layout, 41, NAMEDFN)(layout, JAPANESE, 0, 4);
    draw("locale", layout, 0, 0);
    SLOT(layout, 31, NAMEDFN)(layout, PROPORTIONAL, 2, 5);
    /* family と spaced の描画の後の最後のエラーは、同じ呼び出しの並びでも実行ファイルで違う (docs/measured/dwrite.md)。 */
    error_varies = TRUE;
    draw("family", layout, 0, 0);
    error_varies = FALSE;
    SLOT(layout, 32, RANGEDFN)(layout, 700, 5, 4);
    draw("weight", layout, 0, 0);
    SLOT(layout, 69, SPACEDFN)(layout, F_ONE, 0x40000000u, 0, 3, 5);
    error_varies = TRUE;
    drop("spaced", layout);
    error_varies = FALSE;
}
static void tails(void) {
    static const DWORD PICKED[] = {2, 3, 4, 5, 6, 10, 11, 12, 14, 16};
    DWORD i;
    for (i = 0; i < COUNT(PICKED); i++) {
        const Sample *sample = &SAMPLES[PICKED[i]];
        drop(sample->name, lined_layout(sample, 0x42500000u, 0, sample->length));
    }
}
static void placed(void) {
    DWORD i;
    for (i = 0; i < 4; i++) {
        void *layout = lined_layout(&SAMPLES[2], 0x42500000u, 0, 15);
        SLOT(layout, 3, SETFN)(layout, i);
        SLOT(layout, 4, SETFN)(layout, i % 3);
        drop("aligned", layout);
    }
    for (i = 0; i < 2; i++) {
        void *layout = lined_layout(&SAMPLES[2], 0x42500000u, 2, 8);
        SLOT(layout, 10, SPACINGFN)(layout, i + 1, i == 0 ? 0x41a66666u : 0x3fa66666u, i == 0 ? 0x417b3333u : 0x3fb33333u);
        draw("spacing", layout, 0x3e99999au, 0x3f333333u);
        pixels_per_dip = 0x3fa00000u;
        draw("spacing", layout, 0x3e99999au, 0x3f333333u);
        pixels_per_dip = F_ONE;
        snapping_disabled = 1;
        draw("spacing", layout, 0x3e99999au, 0x3f333333u);
        snapping_disabled = 0;
        release(layout);
    }
}

/* 右から読むレイアウトの線と、向きの食い違うレイアウトの描画。 */
static void turned(void) {
    static const DWORD PICKED[] = {2, 3, 4, 11};
    DWORD i;
    void *layout;
    for (i = 0; i < COUNT(PICKED); i++) {
        const Sample *sample = &SAMPLES[PICKED[i]];
        layout = lined_layout(sample, 0x42500000u, 0, sample->length);
        SLOT(layout, 6, SETFN)(layout, 1);
        draw("turned", layout, 0, 0);
        SLOT(layout, 35, RANGEDFN)(layout, 0x41c00000u, 1, 2);
        drop("turned", layout);
    }
    layout = laid(&SAMPLES[2], 0x42500000u, 0x41800000u);
    SLOT(layout, 7, SETFN)(layout, 2);
    drop("conflict", layout);
}
/* 基線がちょうど画素の半分に来る描画の、揃える向き。MS Gothic の 16 の基線は 13.75。 */
static void halves(void) {
    static const DWORD TOPS[] = {0x3f400000u, 0x3fe00000u, 0xc1640000u, 0xc1740000u, 0xc1820000u};
    /* 横の倍率が 0 の拡大、横の倍率が 0 の 90 度、わずかな斜め、無限と非数の混じる変換。 */
    static const DWORD MATRICES[][6] = {
        {0, 0, 0, F_ONE, 0, 0},          {0, 0, F_NEG_ONE, 0, 0, 0},      {F_ONE, 0x33000000u, 0, F_ONE, 0, 0}, {F_ONE, 0, 0x33000000u, F_ONE, 0, 0},
        {F_NAN, 0, 0, F_ONE, 0, 0},      {F_ONE, 0, 0, F_ONE, F_NAN, 0}, {F_ONE, 0, 0, F_ONE, 0, F_NAN},       {F_ONE, 0, 0, 0x7f800000u, 0, 0},
        {0x40400000u, 0, 0, 0x3f99999au, 0x3e800000u, 0x3e99999au},
    };
    static const DWORD SCALES[] = {0x7f800000u, 0x00000001u, 0x7f7fffffu, 0x3f99999au, 0x3eaaaaabu};
    DWORD i;
    void *layout = laid(&SAMPLES[2], 0x447a0000u, 0x41800000u);
    for (i = 0; i < COUNT(TOPS); i++) {
        draw("half", layout, 0, TOPS[i]);
    }
    for (i = 0; i < COUNT(MATRICES); i++) {
        DWORD k;
        for (k = 0; k < 6; k++) {
            transform[k] = MATRICES[i][k];
        }
        draw("matrix", layout, 0, 0x3f333333u);
    }
    for (i = 0; i < 6; i++) {
        transform[i] = i == 0 || i == 3 ? F_ONE : 0;
    }
    for (i = 0; i < COUNT(SCALES); i++) {
        pixels_per_dip = SCALES[i];
        draw("pixels", layout, 0, 0x3f333333u);
    }
    pixels_per_dip = F_ONE;
    release(layout);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwunder");
    renderer = LINED;
    sizes();
    split();
    tails();
    placed();
    turned();
    halves();
    put("dwunder: done\r\n");
    ExitProcess(42);
}
