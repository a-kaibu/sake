/*
 * W の書体の関数の、大きい「ＭＳ ゴシック」(gdi32 の CreateFontW・GetOutlineTextMetricsW・TextOutW・GetCharABCWidthsFloatW・
 * GetTextExtentPoint32W)。体験版 47d8 (BGI) の、注意書きの前と同じ論理フォント: 高さ 120・幅 60 と高さ 140・幅 70、太さ 100・
 * SHIFTJIS_CHARSET・品質 PROOF・FIXED_PITCH の書体を、色の表が白から黒へ並ぶ 8 ビットの DIB に選ぶ。
 *
 * 出力の書き方は widefont.h と bigfont.h。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "bigfont.h"

static const WCHAR texts[] = {
    'a', 'W', '@', 'g', '%', '&', '8', 'i', 'Q', 'f', '{', '~', 0x00D7, 0x03A9, 0x0416, 0x2026, 0x2160, 0x2192, 0x222B, 0x2460,
    0x2606, 0x266A, 0x3001, 0x300C, 0x3042, 0x3093, 0x304C, 0x30A2, 0x30DD, 0x30FC, 0x4E00, 0x6F22, 0x9B31, 0x5316, 0x98A8, 0x8A9E,
    0x7D42, 0x4E86, 0xFF01, 0xFF21, 0xFF76, 0xFF9E, 0xFFE5, 0};

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bigfont: start\r\n");
    list(0x80, gothic, 1);
    dc = gray_dc(BIG_WIDTH, BIG_HEIGHT);
    big_font("120", dc, CreateFontW(120, 60, 0, 0, 100, 0, 0, 0, 0x80, 4, 0, 2, 1, gothic), texts);
    big_font("140", dc, CreateFontW(140, 70, 0, 0, 100, 0, 0, 0, 0x80, 4, 0, 2, 1, gothic), texts);
    put("bigfont: exit\r\n");
    ExitProcess(42);
}
