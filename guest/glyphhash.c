/*
 * GetGlyphOutlineW の形を CP932 の全ての文字で確かめるゲスト。msgothic.ttc の MS PGothic の字を GGO で受け取り、
 * GLYPHMETRICS・必要な大きさ・書かれた全てのバイトの FNV-1a を、先のバイトごとに 1 行で書く (行は字の数とハッシュ)。
 *
 * - 高さ -24・太さ 400 の GGO_GRAY8_BITMAP と GGO_BITMAP は全ての字。
 * - 太さ 700、GGO_GRAY2_BITMAP・GGO_GRAY4_BITMAP、他の高さは 16 字ごとに 1 字。
 * 1 バイトの字は先のバイト 0 の行にまとめる。外字 (0xF0 から 0xF9) と、CP932 に無い並びは飛ばす。
 */
#include "out.h"
#include "glyphs.h"

/* 高さと太さと形式の一組。step 字ごとに 1 字を尋ねる。 */
static void sweep(HDC dc, int height, int weight, UINT format, DWORD step) {
    HGDIOBJ font = CreateFontA(height, 0, 0, 0, weight, 0, 0, 0, 0x80, 0, 0, 0, 0, "MS PGothic");
    HGDIOBJ old = SelectObject(dc, font);
    DWORD lead;
    DWORD seen = 0;
    put("height=");
    put_hex((DWORD)height);
    put(" weight=");
    put_hex((DWORD)weight);
    put(" format=");
    put_hex(format);
    put("\r\n");
    for (lead = 0; lead <= 0xFC; lead = next_lead(lead)) {
        DWORD count = 0;
        DWORD hash = row(dc, NOTHING, lead, format, step, &seen, &count);
        put("  lead=");
        put_hex(lead);
        put(" count=");
        put_hex(count);
        put(" hash=");
        put_hex(hash);
        put("\r\n");
    }
    SelectObject(dc, old);
    DeleteObject(font);
}

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphhash: start\r\n");
    dc = CreateCompatibleDC(NULL);
    sweep(dc, -24, 400, GGO_GRAY8_BITMAP, 1);
    sweep(dc, -24, 700, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -24, 400, GGO_BITMAP, 1);
    sweep(dc, -24, 700, GGO_GRAY2_BITMAP, 16);
    sweep(dc, -24, 400, GGO_GRAY4_BITMAP, 16);
    sweep(dc, -20, 400, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -36, 400, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -48, 700, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -64, 400, GGO_GRAY8_BITMAP, 16);
    DeleteDC(dc);
    put("glyphhash: end\r\n");
    ExitProcess(42);
}
