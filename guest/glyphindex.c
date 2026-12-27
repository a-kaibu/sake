/*
 * 字の番号の GetGlyphOutlineW (GGO_GLYPH_INDEX): ANTIALIASED_QUALITY の機械のフォントの、4 段と 8 段の濃さの形。
 *
 * 面と高さと字ごとに、形式の番号、戻り値、GLYPHMETRICS の 5 語、形の DWORD を並べる。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT DWORD WINAPI GetGlyphIndicesW(HDC dc, const unsigned short *text, int count, unsigned short *glyphs, DWORD flags);
IMPORT DWORD WINAPI GetGlyphOutlineW(HDC dc, UINT code, UINT format, void *metrics, DWORD size, void *buffer, const void *matrix);

#define GLYPHS 7

void entry(void) {
    static const DWORD identity[4] = {0x00010000u, 0, 0, 0x00010000u};
    static const unsigned short text[GLYPHS + 1] = {'A', 'j', 'W', '_', 'g', '@', '|', 0};
    /* Verdana と Microsoft Sans Serif の 13 画素は gasp が灰色にしない大きさなので、20 画素で読む。 */
    static const int heights[4][3] = {{-13, -24, -48}, {-20, -24, -48}, {-20, -24, -48}, {-13, -24, -48}};
    static const char *const faces[] = {"MS Gothic", "Verdana", "Microsoft Sans Serif", "Segoe UI"};
    static DWORD buffer[2048];
    unsigned short glyphs[GLYPHS];
    HDC dc;
    int f, h, g, i;
    DWORD format;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    for (f = 0; f < 4; f++) {
        for (h = 0; h < 3; h++) {
            SelectObject(dc, CreateFontA(heights[f][h], 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, faces[f]));
            GetGlyphIndicesW(dc, text, GLYPHS, glyphs, 0);
            put(faces[f]);
            put(" ");
            put_hex((DWORD)heights[f][h]);
            put("\r\n");
            for (g = 0; g < GLYPHS; g++) {
                for (format = 5; format <= 6; format++) {
                    DWORD gm[5] = {0, 0, 0, 0, 0};
                    DWORD size;
                    for (i = 0; i < 2048; i++) {
                        buffer[i] = 0;
                    }
                    size = GetGlyphOutlineW(dc, glyphs[g], format | 0x80u, gm, sizeof buffer, buffer, identity);
                    put_hex(format);
                    put(" ");
                    put_hex(glyphs[g]);
                    put(" ");
                    put_hex(size);
                    for (i = 0; i < 5; i++) {
                        put(" ");
                        put_hex(gm[i]);
                    }
                    for (i = 0; size != 0xFFFFFFFFu && i < (int)size / 4; i++) {
                        put(i % 8 == 0 ? "\r\n " : " ");
                        put_hex(buffer[i]);
                    }
                    put("\r\n");
                }
            }
        }
    }
    ExitProcess(42);
}
