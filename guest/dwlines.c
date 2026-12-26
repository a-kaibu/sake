/*
 * DirectWrite の文字のレイアウトの、行と文字のまとまりの寸法 (GetMetrics・GetLineMetrics・GetClusterMetrics)。書体は MS ゴシック。
 *
 * - <文字列> <幅> <折り返し> <大きさ>: 文字列・レイアウトの幅・折り返しの方法・大きさごとの、全体の寸法の 9 語と、行ごとの
 *   長さ/後ろの空白/改行の長さ/高さ/基線/切り詰めたか。
 * - <文字列> clusters: まとまりごとの幅と、長さと印の語。
 * - spacing: 行の間隔の方法と、行の高さと、基線。
 * - aligned: 揃え方と、段落の揃え方と、読む向き。
 * - glued: 行より広い字の後の折り返せる所と、空白の印の付く折り返さない文字 (U+00A0)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

static const WCHAR S_GLUED[] = {'-', 0xA0, 'a', ' ', '-', 0xA0, 'b'};
static const Sample GLUED = SAMPLE("glued", S_GLUED);

static void *made_layout(const Sample *sample, void *format, DWORD width, DWORD height) {
    void *got = NULL;
    SLOT(factory, 18, LAYOUTFN)(factory, sample->units, sample->length, format, width, height, &got);
    return got;
}

static void shown(const Sample *sample, void *format, DWORD width, DWORD wrapping, DWORD size, BOOL each) {
    void *layout = made_layout(sample, format, width, 0x42c80000u);
    SLOT(layout, 5, SETFN)(layout, wrapping);
    add(sample->name);
    add(" ");
    add_hex(width, 8);
    add_field(" ", wrapping);
    add(" ");
    add_hex(size, 8);
    metrics_and_lines("", layout);
    if (each) {
        clusters(sample->name, layout);
    }
    release(layout);
}

/* 0、1、20、50、100、1000 と、数の上の端。 */
static const DWORD WIDTHS[] = {0, F_ONE, 0x41a00000u, 0x42480000u, 0x42c80000u, 0x447a0000u, F_MAX};

void entry(void) {
    static const DWORD SIZES[] = {0x41500000u, 0x41200000u};
    static const DWORD SPACINGS[][3] = {{0, 0, 0}, {1, 0x41f00000u, 0x41a00000u}, {1, 0, 0}, {2, 0x40000000u, F_ONE}, {2, 0x3f000000u, 0x3f000000u}};
    DWORD i, k, w;
    void *format;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwlines");
    format = gothic(0x41800000u);
    for (i = 0; i < COUNT(SAMPLES); i++) {
        for (k = 0; k < COUNT(WIDTHS); k++) {
            for (w = 0; w < 2; w++) {
                shown(&SAMPLES[i], format, WIDTHS[k], w, 0x41800000u, k == 5 && w == 0);
            }
        }
        for (w = 2; w < 5; w++) {
            shown(&SAMPLES[i], format, 0x42000000u, w, 0x41800000u, 0);
        }
    }
    for (k = 0; k < COUNT(SIZES); k++) {
        void *sized = gothic(SIZES[k]);
        for (i = 0; i < COUNT(SAMPLES); i++) {
            shown(&SAMPLES[i], sized, 0x42480000u, 0, SIZES[k], 1);
        }
        release(sized);
    }
    for (k = 0; k < COUNT(SPACINGS); k++) {
        void *layout = made_layout(&SAMPLES[2], format, 0x42480000u, 0x42c80000u);
        add_field("spacing ", k);
        add(" set=");
        add_hex((DWORD)SLOT(layout, 10, THREEFN)(layout, SPACINGS[k][0], SPACINGS[k][1], SPACINGS[k][2]), 8);
        metrics_and_lines("", layout);
        release(layout);
    }
    for (k = 0; k < 4 * 3 * 2; k++) {
        void *layout = made_layout(&SAMPLES[2], format, 0x42480000u, 0x42c80000u);
        add_field("aligned ", k % 4);
        add_field(" ", k / 4 % 3);
        add_field(" ", k / 12);
        add_field(" set=", (DWORD)SLOT(layout, 3, SETFN)(layout, k % 4));
        add_field(",", (DWORD)SLOT(layout, 4, SETFN)(layout, k / 4 % 3));
        add_field(",", (DWORD)SLOT(layout, 6, SETFN)(layout, k / 12));
        metrics_and_lines("", layout);
        release(layout);
    }
    /* 幅 1 と 20。 */
    shown(&GLUED, format, F_ONE, 0, 0x41800000u, 1);
    shown(&GLUED, format, 0x41a00000u, 0, 0x41800000u, 1);
    release(format);
    put("dwlines: done\r\n");
    ExitProcess(42);
}
