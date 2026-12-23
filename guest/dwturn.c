/*
 * DirectWrite の文字のレイアウトを右から読むとき (DWRITE_READING_DIRECTION_RIGHT_TO_LEFT) の、左から書く文字の並び方。書体は MS ゴシック。
 *
 * - 行: 文字列の番号と箱の幅ごとに、向きの深さ (maxBidiReorderingDepth)、行ごとの長さ、まとまりごとの向き (r が右から、l が左から)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

static const WCHAR A[] = {'a', 'b', 'c'}, B[] = {'a', 'b', '\t', 'c', '\t', 'd'}, C[] = {'a', ' ', '1', ' ', '2', '5', ' '},
                   D[] = {'a', '\r', '\n', 'b', ' ', 'd', '\t', '\n', 'e'}, E[] = {0x6F22, 0x5B57, 0x304B, 0x30FC, 0x30A2, 0x3005}, F[] = {'a', 'b', ' ', '\t', ' ', ' ', 'c', 0x3000},
                   G[] = {0x3000, 'a', ' ', 0xE9, ' '}, H[] = {'e', 0x301, ' ', 'x'}, I[] = {0xD842, 0xDF9F, ' ', 'q'}, J[] = {'a', '\t', ' ', 'b', '1', '\t', 'c', '1'},
                   K[] = {'a', ' ', 0x85, ' ', 'c', 0x0B, 'd'}, L[] = {'\t', 'a', '\t'}, M[] = {'a', '\t', ' ', '\t', 0x3B1, ' ', ' ', 0x416}, N[] = {' ', '\n', 'a', ' ', ' '};
static const Sample TEXTS[] = {SAMPLE("A", A), SAMPLE("B", B), SAMPLE("C", C), SAMPLE("D", D), SAMPLE("E", E), SAMPLE("F", F), SAMPLE("G", G), SAMPLE("H", H), SAMPLE("I", I), SAMPLE("J", J), SAMPLE("K", K), SAMPLE("L", L), SAMPLE("M", M), SAMPLE("N", N), {"O", 0, A}};
static const DWORD SIDES[] = {0x41200000u, 0x41e00000u, 0x42480000u, 0x447a0000u};

void entry(void) {
    void *format;
    DWORD i, k, n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwturn");
    format = gothic(0x41800000u);
    for (i = 0; i < COUNT(TEXTS); i++) {
        for (k = 0; k < COUNT(SIDES); k++) {
            DWORD metrics[9], lines[16][6], clusters[16][2], count = 0;
            void *layout = NULL;
            SLOT(factory, 18, LAYOUTFN)(factory, TEXTS[i].units, TEXTS[i].length, format, SIDES[k], 0x42c80000u, &layout);
            SLOT(layout, 6, SETFN)(layout, 1);
            SLOT(layout, 60, OUTFN)(layout, (void **)metrics);
            add(TEXTS[i].name);
            add_field(" ", k);
            add_field(" depth=", metrics[7]);
            SLOT(layout, 59, ITEMSFN)(layout, lines, COUNT(lines), &count);
            for (n = 0; n < count; n++) add_field(n == 0 ? " lines=" : ",", lines[n][0]);
            add(" ");
            SLOT(layout, 62, ITEMSFN)(layout, clusters, COUNT(clusters), &count);
            for (n = 0; n < count; n++) add(clusters[n][1] & 0x100000u ? "r" : "l");
            flush();
            release(layout);
        }
    }
    release(format);
    put("dwturn: done\r\n");
    ExitProcess(42);
}
