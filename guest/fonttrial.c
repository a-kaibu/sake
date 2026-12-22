/*
 * 機械のフォント (msgothic.ttc の MS PGothic) の太さ 400 の GetTextExtentPoint32W と GetGlyphOutlineW (guest/fontglyph.h)。
 * NULL の DC と、既定のビットマップのフォントも問う。
 */
#include "fontglyph.h"

void entry(void) {
    static const WCHAR one[] = { 's' };
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fonttrial: start\r\n");
    dc = CreateCompatibleDC(NULL);
    extent(NULL, "null.dc", one, 1);
    put("null.dc ");
    glyph(NULL, 's', GGO_GRAY8_BITMAP);
    put("stock ");
    glyph(dc, 's', GGO_GRAY8_BITMAP);
    face(dc, 400);
    DeleteDC(dc);
    put("fonttrial: end\r\n");
    ExitProcess(42);
}
