/*
 * DirectWrite の文字のレイアウトの、幅を超える行の切り詰め (SetTrimming) の幅。書体は MS ゴシック。
 *
 * - 行: 文字列・切る単位・区切りの文字・残す区切りの数ごとに、幅の並びの答え (空白を除く幅 / 含む幅 / 切り詰めたか)。
 * - low: 高さに一行だけ入る箱で折り返す行の、寸法と行の寸法。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *TRIMFN)(void *self, const DWORD *trimming, void *sign);

static const WCHAR C_PATH[] = {'a', 'b', '/', 'c', 'd', 'e', '/', 'f', '/', 'g', 'h', 'i'}, C_WORDS[] = {' ', 'a', ' ', ' ', 'b', 'c', ' ', 0x3042, 0x6F22, ' ', 'd', 'e', 'f', ' ', ' '},
                   C_TABS[] = {'a', '\t', 'b', '/', '\t', 'c', '/', ' '}, C_PAIR[] = {'/', 0xD842, 0xDF9F, '/', 0xD842, 0xDF9F, 'a', '/', '/'};
static const Sample TEXTS[] = {SAMPLE("path", C_PATH), SAMPLE("words", C_WORDS), SAMPLE("tabs", C_TABS), SAMPLE("pair", C_PAIR)};
static const DWORD DELIMITERS[] = {0, '/', ' ', 0x20B9F, 'e'};
static const DWORD SIDES[] = {0x00000000u, 0x40e00000u, 0x41200000u, 0x41880000u, 0x41c00000u, 0x41f80000u, 0x42200000u, 0x42440000u, 0x42600000u, 0x42800000u, 0x428e0000u, 0x42b00000u, 0x42d00000u};

void entry(void) {
    void *format;
    DWORD i, k, n, w;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwtrim");
    format = gothic(0x41800000u);
    for (i = 0; i < COUNT(TEXTS); i++) {
        for (k = 0; k < COUNT(DELIMITERS) * 2; k++) {
            for (n = 0; n < 4; n++) {
                add(TEXTS[i].name);
                add_field(" ", k % 2 + 1);
                add_field(" ", DELIMITERS[k / 2]);
                add_field(" ", n);
                for (w = 0; w < COUNT(SIDES); w++) {
                    const DWORD trim[3] = {k % 2 + 1, DELIMITERS[k / 2], n};
                    DWORD metrics[9], items[6], count = 0;
                    void *layout = NULL;
                    SLOT(factory, 18, LAYOUTFN)(factory, TEXTS[i].units, TEXTS[i].length, format, SIDES[w], 0x42c80000u, &layout);
                    SLOT(layout, 5, SETFN)(layout, 1);
                    SLOT(layout, 9, TRIMFN)(layout, trim, NULL);
                    SLOT(layout, 60, OUTFN)(layout, (void **)metrics);
                    SLOT(layout, 59, ITEMSFN)(layout, items, 1, &count);
                    add(" ");
                    add_hex(metrics[2], 8);
                    add("/");
                    add_hex(metrics[3], 8);
                    add("/");
                    add_hex(items[5], 1);
                    release(layout);
                }
                flush();
            }
        }
    }
    for (k = 0; k < COUNT(DELIMITERS) * 4; k++) {
        for (w = 0; w < COUNT(SIDES); w++) {
            const DWORD trim[3] = {k % 2 + 1, DELIMITERS[k / 2 % COUNT(DELIMITERS)], k / 2 < COUNT(DELIMITERS)};
            void *layout = NULL;
            SLOT(factory, 18, LAYOUTFN)(factory, C_PATH, COUNT(C_PATH), format, SIDES[w], 0x41800000u, &layout);
            SLOT(layout, 5, SETFN)(layout, w % 2 ? 0 : 4);
            SLOT(layout, 9, TRIMFN)(layout, trim, NULL);
            add_field("low ", k);
            metrics_and_lines("", layout);
            release(layout);
        }
    }
    release(format);
    put("dwtrim: done\r\n");
    ExitProcess(42);
}
