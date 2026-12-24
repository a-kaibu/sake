/*
 * DirectWrite の文字のレイアウトの寸法 (GetMetrics・GetLineMetrics・GetClusterMetrics) が、寸法を変える性質でどう変わるか。書体は MS ゴシック。
 *
 * - justified: 両端揃え。まとまりの幅が広がるか。
 * - lastline: 最後の行を折り返さない性質 (SetLastLineWrapping) と、切り詰めと、高さ。
 * - trimmed <折り返しの方法>: 切り詰めの印の無い切り詰め (SetTrimming) で、幅を超える行。
 * - lastwrap: 最後の行を折り返さない性質と、折り返しの方法ごと。偶数は切り詰めなし、奇数は文字ごとの切り詰め。
 * - delimited: 区切りの文字と、残す区切りの数のある切り詰め。
 * - directed <読む向き> <行の進む向き>: 横書きの組と、食い違う組。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *TRIMFN)(void *self, const DWORD *trimming, void *sign);

static const WCHAR C_WORDS[] = {'a', 'b', ' ', 'c', 'd', 'e', ' ', ' ', 0x3042, 0x6F22, '1', ' ', 'f', 'g', 'h', 'i', 'j', '\t', 'k'};
static const Sample TEXT = SAMPLE("text", C_WORDS);
static const DWORD SIDES[] = {0x41a80000u, 0x42300000u, 0x42740000u, 0x43160000u};
static void *format;

static void *laid(DWORD width, DWORD height) {
    void *got = NULL;
    SLOT(factory, 18, LAYOUTFN)(factory, TEXT.units, TEXT.length, format, width, height, &got);
    return got;
}
static void shown(const char *name, void *layout) {
    metrics_and_lines(name, layout);
    clusters(name, layout);
    release(layout);
}

void entry(void) {
    static const DWORD TRIMS[][3] = {{0, 0, 0}, {1, 0, 0}, {2, 0, 0}};
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwjustcl");
    format = gothic(0x41800000u);
    for (i = 0; i < COUNT(SIDES); i++) {
        for (k = 0; k < 5; k++) {
            void *layout = laid(SIDES[i], 0x42c80000u);
            SLOT(layout, 3, SETFN)(layout, 3);
            SLOT(layout, 5, SETFN)(layout, k);
            add_field("justified ", k);
            shown("", layout);
        }
        for (k = 0; k < COUNT(TRIMS) * 3; k++) {
            static const DWORD HEIGHTS[] = {0, 0x42000000u, 0x42c80000u};
            void *layout = laid(SIDES[i], HEIGHTS[k / 3]);
            SLOT(layout, 9, TRIMFN)(layout, TRIMS[k % 3], NULL);
            SLOT(layout, 74, SETFN)(layout, 0);
            add_field("lastline ", k);
            shown("", layout);
        }
        for (k = 0; k < COUNT(TRIMS) * 5; k++) {
            void *layout = laid(SIDES[i], 0x42c80000u);
            SLOT(layout, 5, SETFN)(layout, k / 3);
            SLOT(layout, 9, TRIMFN)(layout, TRIMS[k % 3], NULL);
            add_field("trimmed ", k / 3);
            shown("", layout);
        }
        for (k = 0; k < 20; k++) {
            static const DWORD HEIGHTS[] = {0, 0x42000000u};
            void *layout = laid(SIDES[i], HEIGHTS[k / 10]);
            const DWORD trim[3] = {k % 2, 0, 0};
            SLOT(layout, 5, SETFN)(layout, k / 2 % 5);
            SLOT(layout, 9, TRIMFN)(layout, trim, NULL);
            SLOT(layout, 74, SETFN)(layout, 0);
            add_field("lastwrap ", k);
            shown("", layout);
        }
        for (k = 0; k < 16; k++) {
            static const DWORD DELIMITERS[] = {' ', 'c', 0x3042, 'z'};
            void *layout = laid(SIDES[i], 0x42c80000u);
            const DWORD trim[3] = {k % 2 + 1, DELIMITERS[k / 4], k / 2 % 2 + 1};
            SLOT(layout, 5, SETFN)(layout, 1);
            SLOT(layout, 9, TRIMFN)(layout, trim, NULL);
            add_field("delimited ", k);
            shown("", layout);
        }
        for (k = 0; k < 16; k++) {
            void *layout;
            if (k % 4 >= 2 && k / 4 >= 2) {
                continue;
            }
            layout = laid(SIDES[i], 0x42c80000u);
            SLOT(layout, 6, SETFN)(layout, k % 4);
            SLOT(layout, 7, SETFN)(layout, k / 4);
            add_field("directed ", k % 4);
            add_field(" ", k / 4);
            /* 右から読むときのまとまりの印は、文字の向きの決まりで決まる。 */
            if (k % 4 == 1) {
                metrics_and_lines("", layout);
                release(layout);
            } else {
                shown("", layout);
            }
        }
    }
    release(format);
    put("dwjustcl: done\r\n");
    ExitProcess(42);
}
