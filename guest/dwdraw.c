/*
 * DirectWrite の文字のレイアウトの描画 (IDWriteTextLayout::Draw) が、描き手 (IDWriteTextRenderer) を呼ぶ順と引数。
 *
 * - run: DrawGlyphRun の位置・測り方・字の並び・送り幅・ずらし・向きと、説明 (地域・文字列・字との対応・文字列の中の位置)。
 * - under・strike: 下線と取り消し線の位置と、寸法の語。
 * - snap・transform・ppd: 画素に揃えるかの問い合わせ。答えを変えた描画では、位置の揃え方が変わる。
 * - fail: 呼び出しのそれぞれが失敗を返したときの Draw の答えと、続きの呼び出し。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

static void *drawn_layout;
static void null_renderer(void) { result("null renderer", SLOT(drawn_layout, 58, DRAWFN)(drawn_layout, NULL, NULL, 0, 0)); }

/* 位置の揃え方: 倍率と、変換の行列 (拡大・ずらし・90 度・斜め) と、揃えない描き手。 */
static void snapped(void) {
    static const DWORD SCALES[] = {F_ONE, 0x3fa00000u, 0x40000000u, 0, F_NEG_ONE, F_NAN};
    static const DWORD MATRICES[][6] = {
        {F_ONE, 0, 0, F_ONE, 0x3e800000u, 0x3e99999au},
        {0x40000000u, 0, 0, 0x40000000u, 0, 0},
        {0, F_ONE, F_NEG_ONE, 0, 0, 0x3e99999au},
        {F_ONE, 0x3f000000u, 0, F_ONE, 0, 0},
        {F_ONE, 0, 0, 0, 0, 0},
        {F_ONE, 0, 0, F_NEG_ONE, 0, 0x3e99999au},
    };
    static const DWORD PLAIN[6] = {F_ONE, 0, 0, F_ONE, 0, 0};
    DWORD i, k;
    void *layout = laid(&SAMPLES[2], 0x42480000u, 0x41480000u);
    for (i = 0; i < 2; i++) {
        snapping_disabled = (BOOL)i;
        draw(i == 0 ? "snapped" : "loose", layout, 0x3e99999au, 0x3f333333u);
    }
    snapping_disabled = 0;
    for (i = 0; i < COUNT(SCALES); i++) {
        pixels_per_dip = SCALES[i];
        draw("scaled", layout, 0x3e99999au, 0x3f333333u);
    }
    pixels_per_dip = F_ONE;
    for (i = 0; i < COUNT(MATRICES); i++) {
        for (k = 0; k < 6; k++) {
            transform[k] = MATRICES[i][k];
        }
        draw("moved", layout, 0x3e99999au, 0x3f333333u);
    }
    for (k = 0; k < 6; k++) {
        transform[k] = PLAIN[k];
    }
    for (i = 1; i <= 7; i++) {
        failing = i;
        draw("fail", layout, 0, 0);
    }
    failing = 0;
    drawn_layout = layout;
    guarded("null renderer", null_renderer);
    release(layout);
}
/* 範囲ごとの書式で、字の並びが分かれるところ。 */
static void ranged(void) {
    static const WCHAR JAPANESE[] = {'j', 'a', '-', 'j', 'p', 0};
    void *layout = laid(&SAMPLES[2], 0x447a0000u, 0x41800000u);
    SLOT(layout, 36, RANGEDFN)(layout, 1, 1, 7);
    draw("underlined", layout, 0, 0);
    SLOT(layout, 37, RANGEDFN)(layout, 1, 3, 9);
    draw("struck", layout, 0, 0);
    SLOT(layout, 35, RANGEDFN)(layout, 0x41c00000u, 6, 5);
    draw("larger", layout, 0, 0);
    SLOT(layout, 32, RANGEDFN)(layout, 700, 2, 2);
    draw("bolder", layout, 0, 0);
    SLOT(layout, 41, NAMEDFN)(layout, JAPANESE, 0, 1);
    draw("locale", layout, 0, 0);
    SLOT(layout, 69, SPACEDFN)(layout, F_ONE, 0x40000000u, 0x41200000u, 9, 3);
    draw("spaced", layout, 0, 0);
    metrics_and_lines("ranged", layout);
    clusters("ranged", layout);
    release(layout);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwdraw");
    for (i = 0; i < COUNT(SAMPLES); i++) {
        void *layout = laid(&SAMPLES[i], 0x42480000u, 0x41800000u);
        draw(SAMPLES[i].name, layout, 0, 0);
        release(layout);
    }
    ranged();
    snapped();
    put("dwdraw: done\r\n");
    ExitProcess(42);
}
