/*
 * ID3DXFont の DrawTextA・DrawTextW。d3dxfont.c の偽の装置を使う。
 *
 * 渡したスプライトは呼ばれた方法と引数を書く偽の物で、字の並べ方が Draw の引数に出る。
 * 最後の場面はスプライトを渡さず、フォントが自分で作るスプライトが装置に呼ぶ方法を並べる。
 */
#define D3DXGLYPH
#include "d3dxfont.c"

#include "d3dxdraw.h"

/* 揃え、折り返し、タブ、切り取り、寸法だけの指定。 */
static void laid_out(void) {
    static const WCHAR plain[] = L"Ag i";
    static const WCHAR lines[] = L"To AV\r\nfi y\n\nz ";
    static const WCHAR words_text[] = L"one two  three four-five sixseveneightnineten x";
    static const WCHAR tabs[] = L"a\tbb\tccccccccc\td";
    static const WCHAR amps[] = L"a&b&&c&";
    DWORD rect[4] = {0, 0, 400, 100};
    if (!created_font(16, L"MS Gothic")) {
        return;
    }
    drawn("plain", FAKE, plain, -1, WIDE, 0);
    drawn("count 2", FAKE, plain, 2, WIDE, 0);
    drawn("count 0", FAKE, plain, 0, WIDE, 0);
    drawn("empty", FAKE, L"", -1, WIDE, 0);
    drawn("lines", FAKE, lines, -1, WIDE, 0);
    drawn("lines center vcenter", FAKE, lines, -1, WIDE, 0x1u | 0x4u);
    drawn("lines right bottom", FAKE, lines, -1, WIDE, 0x2u | 0x8u);
    drawn("single center vcenter", FAKE, lines, -1, WIDE, 0x1u | 0x4u | 0x20u);
    drawn("single right bottom", FAKE, lines, -1, WIDE, 0x2u | 0x8u | 0x20u);
    drawn("break", FAKE, words_text, -1, NARROW, 0x10u);
    drawn("break center", FAKE, words_text, -1, NARROW, 0x10u | 0x1u);
    drawn("break calc", NULL, words_text, -1, NARROW, 0x10u | 0x400u);
    drawn("tabs", FAKE, tabs, -1, WIDE, 0);
    drawn("tabs expanded", FAKE, tabs, -1, WIDE, 0x40u);
    drawn("tabs 4", FAKE, tabs, -1, WIDE, 0x40u | 0x80u | 0x400u);
    drawn("clipped", FAKE, lines, -1, SMALL, 0);
    drawn("clipped right", FAKE, lines, -1, SMALL, 0x2u | 0x8u);
    drawn("unclipped", FAKE, lines, -1, SMALL, 0x100u);
    drawn("calc", NULL, lines, -1, WIDE, 0x400u);
    drawn("calc center", NULL, lines, -1, WIDE, 0x400u | 0x1u | 0x4u);
    drawn("calc right bottom single", NULL, lines, -1, WIDE, 0x400u | 0x2u | 0x8u | 0x20u);
    drawn("calc empty", NULL, L"", -1, WIDE, 0x400u);
    drawn("prefix", FAKE, amps, -1, WIDE, 0);
    drawn("no prefix", FAKE, amps, -1, WIDE, 0x800u);
    answered("ansi", METHOD(font, 14, DRAW_TEXT_A)(font, FAKE, "Wy j", -1, rect, 0x1u, 0xFF000000u), rect);
    answered("no rect", METHOD(font, 15, DRAW_TEXT_W)(font, FAKE, plain, -1, NULL, 0, 0xFFFFFFFFu), NULL);
    answered("no string", METHOD(font, 15, DRAW_TEXT_W)(font, FAKE, NULL, -1, NULL, 0, 0xFFFFFFFFu), NULL);
    plain_font("Release", 2);
}

/* 改行、復帰、語の切れ目。字の数が分かる文字列で、行の幅と描く字を調べる。 */
static void broken(void) {
    static const WCHAR *const texts[] = {
        L"AB\nCD",     L"AB\r\nCD", L"AB\rCD",       L"ABC\r\n",    L"AB\n",
        L"AB \r\nCD", L"ABC\n\r",  L"ABC\r\r\nD",    L"A\tB\r\nC", L"ABC\r\nD\r\n"};
    static const WCHAR *const wrapped[] = {L"abcdefghijk",    L"abcd efgh",  L"ab cd  ef   ", L"abc\r\ndefgh ij",
                                           L"ab-cd-ef.gh,ij", L"a, (bc) de", L"   abcdefg"};
    static const Box FOUR = {10, 20, 42, 200};
    DWORD i;
    if (!created_font(16, L"MS Gothic")) {
        return;
    }
    for (i = 0; i < sizeof texts / sizeof *texts; i++) {
        drawn("calc", NULL, texts[i], -1, WIDE, 0x400u);
        drawn("drawn", FAKE, texts[i], -1, WIDE, 0);
    }
    for (i = 0; i < sizeof wrapped / sizeof *wrapped; i++) {
        drawn("calc wrapped", NULL, wrapped[i], -1, FOUR, 0x410u);
        drawn("wrapped", FAKE, wrapped[i], -1, FOUR, 0x10u);
    }
    plain_font("Release", 2);
}

/* 改行だけの行。本物は先頭の行がこうだと例外で落ちるので、出力の最後に置く。 */
static void blank_line(void) {
    if (!created_font(16, L"MS Gothic")) {
        return;
    }
    drawn("calc", NULL, L"AB\r\n\r\nCD", -1, WIDE, 0x400u);
    drawn("drawn", FAKE, L"AB\r\n\r\nCD", -1, WIDE, 0);
    plain_font("Release", 2);
}

/* スプライトを渡さない。 */
static void own_sprite(void) {
    if (!created_font(16, L"MS Gothic")) {
        return;
    }
    hidden = 1;
    drawn("own", NULL, L"Ag", -1, WIDE, 0);
    drawn("own again", NULL, L"g", -1, WIDE, 0);
    said("OnLostDevice", (HRESULT)METHOD(font, 16, PLAIN)(font));
    said("OnResetDevice", (HRESULT)METHOD(font, 17, PLAIN)(font));
    drawn("own after reset", NULL, L"A", -1, WIDE, 0);
    plain_font("Release", 2);
}


void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    hidden = 1;
    laid_out();
    broken();
    own_sprite();
    blank_line();
    put("d3dxdraw: end\r\n");
    ExitProcess(42);
}
