/*
 * DirectWrite の文字のレイアウトの、両端揃え (JUSTIFIED) の余りの分け方。書体は MS ゴシック。
 *
 * - wrapped <文字列> <幅>: 折り返した行を広げた送り幅とずらし。
 * - squeezed <文字列> <幅>: 折り返さない行を縮めた送り幅とずらし。
 * - sized: 大きさと字の間隔の混ざった行。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

static const WCHAR J_WORDS[] = {'a', 'b', ' ', 'c', 'd', ' ', ' ', 'e', 'f', ' ', 'g', 'h', 'i', 'j', 'k', 'l', ' ', 'm', 'n', 'o', 'p', ' ', 'q'};
static const WCHAR J_KANA[] = {0x3042, 0x3044, ' ', 0x3046, 0x3048, 0x3001, 0x304A, 0x304B, 0x3002, 0x300C, 0x304D, 0x304F, 0x300D, 0x3051, 0x6F22, 0x3000, 0x5B57, 0x30FC, 0x30AB};
static const WCHAR J_MARKS[] = {'1', ',', '2', '3', '4', ' ', '(', 'a', 'b', ')', ' ', '-', ' ', 'c', '/', 'd', 0xA0, 'x', '.', ' ', 'y', 0xFF76, 0xFF9E, 0x6F22, 'z', '!'};
static const WCHAR J_TABS[] = {'a', '\t', 'b', ' ', 'c', 'd', ' ', 0xAD, 'e', 0x0301, 'f', 0x200B, 'g', ' ', 'h', '\t', 'i', 'j'};
static const Sample ROWS[] = {SAMPLE("jwords", J_WORDS), SAMPLE("jkana", J_KANA), SAMPLE("jmarks", J_MARKS), SAMPLE("jtabs", J_TABS)};
static const DWORD SIDES[] = {0x41a80000u, 0x41e00000u, 0x420c0000u, 0x42300000u, 0x42540000u, 0x42740000u, 0x428a0000u, 0x42a20000u, 0x42b60000u, 0x42d20000u, 0x43020000u, 0x43160000u, 0x43300000u};

static void shown(const char *kind, const Sample *sample, DWORD width, DWORD wrapping, BOOL mixed) {
    void *layout = laid(sample, width, 0x41800000u);
    SLOT(layout, 3, SETFN)(layout, 3);
    SLOT(layout, 5, SETFN)(layout, wrapping);
    if (mixed) {
        SLOT(layout, 35, RANGEDFN)(layout, 0x41a00000u, 2, 3);
        SLOT(layout, 69, SPACEDFN)(layout, F_ONE, 0x40000000u, 0, 7, 4);
    }
    add(kind);
    add(" ");
    add_hex(width, 8);
    add(" ");
    draw(sample->name, layout, 0, 0);
    metrics_and_lines(sample->name, layout);
    release(layout);
}

void entry(void) {
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwjustify");
    for (i = 0; i < COUNT(ROWS); i++) {
        for (k = 0; k < COUNT(SIDES); k++) {
            shown("wrapped", &ROWS[i], SIDES[k], 0, 0);
            shown("squeezed", &ROWS[i], SIDES[k], 1, 0);
        }
        shown("sized", &ROWS[i], 0x42a20000u, 0, 1);
        shown("sized", &ROWS[i], 0x42a20000u, 1, 1);
    }
    put("dwjustify: done\r\n");
    ExitProcess(42);
}
