/*
 * W の書体の関数の「メイリオ」(gdi32 の EnumFontFamiliesExW・CreateFontW・GetOutlineTextMetricsW)。体験版 47d8 (BGI) の、注意書きの前と同じ論理フォント: 文字集合ごとに列挙し、高さ -120 と -140・
 * 太さ 100・DEFAULT_CHARSET・品質 PROOF の書体の寸法を測る。
 *
 * 出力の書き方は widefont.h と bigfont.h。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "bigfont.h"

static const WCHAR meiryo[] = {0x30E1, 0x30A4, 0x30EA, 0x30AA, 0};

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
    dc = CreateCompatibleDC(NULL);
    big_metrics("120", dc, CreateFontW(-120, 0, 0, 0, 100, 0, 0, 0, 1, 4, 0, 2, 0, meiryo));
    big_metrics("140", dc, CreateFontW(-140, 0, 0, 0, 100, 0, 0, 0, 1, 4, 0, 2, 0, meiryo));
    put("meiryow: exit\r\n");
    ExitProcess(42);
}
