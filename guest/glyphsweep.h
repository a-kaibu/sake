/*
 * GetGlyphOutlineW (GGO_GRAY8_BITMAP) の形を、msgothic.ttc の MS Gothic の高さと幅の組ごとに確かめる道具。glyphsizes.c・
 * glyphlarge.c・glyphwidths.c・glyphwhole.c・glyphdense.c が使う。グリフの命令は大きさで働きが変わり、幅を指定すると横と縦の大きさが違う。
 * 組ごとに 1 行で、A とあの送り幅と、字の数と、形の FNV-1a (glyphsteps.h) を書く。
 *
 * 半角の中点 (U+FF65) は尋ねない: Windows は等幅の面のこの字だけを、msgothic.ttc でなくつないだ別のフォントから描く。
 */
#define LEFT_OUT 0xFF65u
#include "glyphsteps.h"

static void advance(HDC dc, WCHAR ch) {
    GLYPHMETRICS metrics = { 0, 0, { 0, 0 }, 0, 0 };
    GetGlyphOutlineW(dc, ch, GGO_GRAY8_BITMAP, &metrics, 0, NULL, IDENTITY);
    put(" ");
    put_hex((DWORD)(LONG)metrics.inc_x);
}

static void sweep(HDC dc, int height, int width, int weight, DWORD step) {
    HGDIOBJ font = CreateFontA(height, width, 0, 0, weight, 0, 0, 0, 0x80, 0, 0, 0, 0, "MS Gothic");
    HGDIOBJ old = SelectObject(dc, font);
    DWORD lead;
    DWORD seen = 0;
    DWORD count = 0;
    DWORD hash = NOTHING;
    for (lead = 0; lead <= 0xFC; lead = next_lead(lead)) {
        hash = row(dc, hash, lead, GGO_GRAY8_BITMAP, step, &seen, &count);
    }
    put("height=");
    put_hex((DWORD)height);
    put(" width=");
    put_hex((DWORD)width);
    put(" weight=");
    put_hex((DWORD)weight);
    advance(dc, 0x41);
    advance(dc, 0x3042);
    put(" count=");
    put_hex(count);
    put(" hash=");
    put_hex(hash);
    put("\r\n");
    SelectObject(dc, old);
    DeleteObject(font);
}
