/*
 * W の書体の関数の「メイリオ」(gdi32 の EnumFontFamiliesExW・CreateFontW・GetOutlineTextMetricsW・TextOutW・GetCharABCWidthsFloatW・
 * GetTextExtentPoint32W)。体験版 47d8 (BGI) の、注意書きの前と同じ論理フォント: 文字集合ごとに列挙し、高さ -120 と -140・
 * 太さ 100・DEFAULT_CHARSET・品質 PROOF の書体を、色の表が白から黒へ並ぶ 8 ビットの DIB に選ぶ。
 *
 * 出力の書き方は widefont.h と bigfont.h (列挙の塊は widefont.c と同じ)。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "bigfont.h"

static const WCHAR meiryo[] = {0x30E1, 0x30A4, 0x30EA, 0x30AA, 0};
static const WCHAR texts[] = {
    'a', 'W', '@', 'g', '%', '&', '8', 'i', 'Q', 'f', '{', '~', 0x00D7, 0x03A9, 0x0416, 0x2026, 0x2160, 0x2192, 0x222B, 0x2460,
    0x2606, 0x266A, 0x3001, 0x300C, 0x3042, 0x3093, 0x304C, 0x30A2, 0x30DD, 0x30FC, 0x4E00, 0x6F22, 0x9B31, 0x5316, 0x98A8, 0x8A9E,
    0x7D42, 0x4E86, 0xFF01, 0xFF21, 0xFF76, 0xFF9E, 0xFFE5, 0};

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("meiryow: start\r\n");
    list(0x80, meiryo, 1);
    list(0x88, meiryo, 1);
    list(0x86, meiryo, 1);
    list(0x00, meiryo, 1);
    list(0x01, meiryo, 0);
    list(0x80, meiryo, 0);
    list(0x88, meiryo, 0);
    list(0x86, meiryo, 0);
    list(0x00, meiryo, 0);
    dc = gray_dc(BIG_WIDTH, BIG_HEIGHT);
    big_font("120", dc, CreateFontW(-120, 0, 0, 0, 100, 0, 0, 0, 1, 4, 0, 2, 0, meiryo), texts);
    big_font("140", dc, CreateFontW(-140, 0, 0, 0, 100, 0, 0, 0, 1, 4, 0, 2, 0, meiryo), texts);
    put("meiryow: exit\r\n");
    ExitProcess(42);
}
