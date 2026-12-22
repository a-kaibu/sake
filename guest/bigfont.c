/*
 * W の書体の関数の、大きい「ＭＳ ゴシック」(gdi32 の CreateFontW・GetOutlineTextMetricsW・TextOutW・GetCharABCWidthsFloatW・
 * GetTextExtentPoint32W)。体験版 47d8 (BGI) の、注意書きの前と同じ論理フォント: 高さ 120・幅 60 と高さ 140・幅 70、太さ 100・
 * SHIFTJIS_CHARSET・品質 PROOF・FIXED_PITCH の書体を、色の表が白から黒へ並ぶ 8 ビットの DIB に選ぶ。
 *
 * 出力の書き方は widefont.h・fontdib.h・bigfont.h。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "bigfont.h"
#include "fontdib.h"

#define BIG_WIDTH 256
#define BIG_HEIGHT 256

/* `BIG_WIDTH`×`BIG_HEIGHT` の DIB の全ての語の FNV-1a。八つずつ書き下して、sake で動かす命令の数を抑える。 */
static DWORD big_hash(void) {
    const DWORD *word = (const DWORD *)pixels;
    const DWORD *end = word + BIG_WIDTH * BIG_HEIGHT / 4;
    DWORD hash = 0x811C9DC5u;
    while (word != end) {
        hash = (hash ^ word[0]) * 0x01000193u;
        hash = (hash ^ word[1]) * 0x01000193u;
        hash = (hash ^ word[2]) * 0x01000193u;
        hash = (hash ^ word[3]) * 0x01000193u;
        hash = (hash ^ word[4]) * 0x01000193u;
        hash = (hash ^ word[5]) * 0x01000193u;
        hash = (hash ^ word[6]) * 0x01000193u;
        hash = (hash ^ word[7]) * 0x01000193u;
        word += 8;
    }
    return hash;
}

/* `BIG_WIDTH`×`BIG_HEIGHT` の DIB の画素を 0 にする。 */
static void big_clear(void) {
    DWORD *word = (DWORD *)pixels;
    DWORD *end = word + BIG_WIDTH * BIG_HEIGHT / 4;
    while (word != end) {
        word[0] = 0;
        word[1] = 0;
        word[2] = 0;
        word[3] = 0;
        word[4] = 0;
        word[5] = 0;
        word[6] = 0;
        word[7] = 0;
        word += 8;
    }
}

static const WCHAR texts[] = {
    'a', 'W', '@', 'g', '%', '&', '8', 'i', 'Q', 'f', '{', '~', 0x00D7, 0x03A9, 0x0416, 0x2026, 0x2160, 0x2192, 0x222B, 0x2460,
    0x2606, 0x266A, 0x3001, 0x300C, 0x3042, 0x3093, 0x304C, 0x30A2, 0x30DD, 0x30FC, 0x4E00, 0x6F22, 0x9B31, 0x5316, 0x98A8, 0x8A9E,
    0x7D42, 0x4E86, 0xFF01, 0xFF21, 0xFF76, 0xFF9E, 0xFFE5, 0};

/* 書体 `font` の寸法と、文字 `texts` を一つずつ (32, 8) に描いた DIB の要約と、ABC の幅と文字の寸法。
 * 半角の字の GetTextExtentPoint32W の最後のエラーは、実機でも動かすたびに変わる (0 か、呼ぶ前のまま) ので書かない。 */
static void big_font(const char *name, HDC dc, HGDIOBJ font) {
    const WCHAR *unit;
    big_metrics(name, dc, font);
    for (unit = texts; *unit != 0; unit++) {
        put_hex(*unit);
        sizes(dc, "", *unit);
        put("\r\n");
        big_clear();
        SetLastError(MARK);
        line("  drawn", (DWORD)TextOutW(dc, 32, 8, unit, 1));
        line("  error", GetLastError());
        GdiFlush();
        line("  pixels", big_hash());
    }
}

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bigfont: start\r\n");
    list(0x80, gothic, 1);
    dc = gray_dc(BIG_WIDTH, BIG_HEIGHT);
    big_font("120", dc, CreateFontW(120, 60, 0, 0, 100, 0, 0, 0, 0x80, 4, 0, 2, 1, gothic));
    big_font("140", dc, CreateFontW(140, 70, 0, 0, 100, 0, 0, 0, 0x80, 4, 0, 2, 1, gothic));
    put("bigfont: exit\r\n");
    ExitProcess(42);
}
