/*
 * ID3DXFont の字のテクスチャと描画。d3dxfont.c の偽の装置を使う。
 *
 * GetGlyphData の答え、字のテクスチャに書く画素、DrawTextW が装置に呼ぶ方法と、同じ DC の GetGlyphOutlineW の字の形を並べる。
 */
#define D3DXGLYPH
#include "d3dxfont.c"

typedef HRESULT(WINAPI *PRELOAD)(void *, UINT, UINT);
typedef HRESULT(WINAPI *GLYPH)(void *, UINT, void **, void *, void *);
typedef HRESULT(WINAPI *PRELOAD_TEXT)(void *, const WCHAR *, INT);
typedef INT(WINAPI *DRAW_TEXT)(void *, void *, const WCHAR *, INT, void *, DWORD, DWORD);

IMPORT BOOL WINAPI GetCharABCWidthsI(HDC dc, UINT first, UINT count, const unsigned short *glyphs, void *abc);
IMPORT DWORD WINAPI GetGlyphIndicesW(HDC dc, const WCHAR *text, int count, unsigned short *glyphs, DWORD flags);
IMPORT DWORD WINAPI GetGlyphOutlineW(HDC dc, UINT code, UINT format, void *metrics, DWORD size, void *buffer, const void *matrix);

/* GetGlyphOutlineW(GGO_GLYPH_INDEX) の GLYPHMETRICS と形。 */
static void outline(void *dc, unsigned short glyph, UINT format) {
    static const DWORD identity[4] = {0x00010000u, 0, 0, 0x00010000u};
    static DWORD bits[512];
    DWORD metrics[5];
    DWORD size;
    fill(metrics, 0, 5);
    fill(bits, 0, 512);
    size = GetGlyphOutlineW(dc, glyph, format | 0x80u, metrics, sizeof bits, bits, identity);
    put("outline ");
    put_hex(format);
    put(" ");
    put_hex(glyph);
    put(" = ");
    put_hex(size);
    put("\r\n");
    if (size != 0xFFFFFFFFu && size <= sizeof bits) {
        words("gm", metrics, 5);
        words("bits", bits, size / 4);
    }
}

static void glyph_data(unsigned short glyph) {
    DWORD box[4], cell[2];
    void *texture = NULL;
    fill(box, 0, 4);
    fill(cell, 0, 2);
    said("GetGlyphData", METHOD(font, 9, GLYPH)(font, glyph, &texture, box, cell));
    put(texture != NULL ? "texture\r\n" : "no texture\r\n");
    words("box", box, 4);
    words("cell", cell, 2);
}

static void drawn(const char *what, const WCHAR *text, DWORD flags, DWORD color) {
    DWORD rect[4];
    rect[0] = 10;
    rect[1] = 20;
    rect[2] = 300;
    rect[3] = 200;
    put(what);
    put(" = ");
    put_hex((DWORD)METHOD(font, 15, DRAW_TEXT)(font, NULL, text, -1, rect, flags, color));
    put("\r\n");
    words("rect", rect, 4);
}

static void one_face(INT height, UINT weight, const WCHAR *face) {
    static const WCHAR text[] = L"Ag i";
    static const WCHAR lines[] = L"To AV\nfi y";
    unsigned short glyphs[4];
    DWORD i;
    void *dc;
    made_count = 0;
    vertex_made = 0;
    block_made = 0;
    index_made = 0;
    font = NULL;
    said("Create", D3DXCreateFontW(&device, height, 0, weight, 1, 0, 1, 0, 0, 0, face, &font));
    if (font == NULL) {
        return;
    }
    dc = ((void *(WINAPI *)(void *))(*(void ***)font)[8])(font);
    GetGlyphIndicesW(dc, text, 4, glyphs, 0);
    for (i = 0; i < 4; i++) {
        outline(dc, glyphs[i], 1); /* GGO_BITMAP */
        outline(dc, glyphs[i], 6); /* GGO_GRAY8_BITMAP */
    }
    said("PreloadTextW", METHOD(font, 13, PRELOAD_TEXT)(font, text, -1));
    for (i = 0; i < 4; i++) {
        glyph_data(glyphs[i]);
    }
    said("PreloadCharacters", METHOD(font, 10, PRELOAD)(font, 'B', 'C'));
    drawn("DrawTextW calc", text, 0x400, 0xFFFFFFFFu);
    drawn("DrawTextW", text, 0, 0xFF00FF00u);
    drawn("DrawTextW lines", lines, 0x1u | 0x4u, 0x80FF0000u);
    plain_font("Release", 2);
}

/* 形を読まずに、GetGlyphOutlineW(GGO_GLYPH_INDEX) の戻り値と GLYPHMETRICS。 */
static void sized(void *dc, unsigned short glyph, UINT format) {
    static const DWORD identity[4] = {0x00010000u, 0, 0, 0x00010000u};
    DWORD gm[5];
    fill(gm, 0, 5);
    put("sized ");
    put_hex(format);
    put(" = ");
    put_hex(GetGlyphOutlineW(dc, glyph, format | 0x80u, gm, 0, NULL, identity));
    put("\r\n");
    words("gm", gm, 5);
}

/* 字の置き方の式を決めるための、多くの字の寸法と GetGlyphData の箱。 */
static void placed(INT height, const WCHAR *face) {
    static const WCHAR text[] = L"ABIJMWijl.,'-_mw1fgy@|";
    unsigned short glyphs[22];
    DWORD metrics[15], widths[3];
    DWORD i;
    void *dc;
    made_count = 0;
    vertex_made = 0;
    block_made = 0;
    index_made = 0;
    font = NULL;
    said("Create", D3DXCreateFontW(&device, height, 0, 400, 1, 0, 1, 0, 0, 0, face, &font));
    if (font == NULL) {
        return;
    }
    dc = ((void *(WINAPI *)(void *))(*(void ***)font)[8])(font);
    fill(metrics, 0, 15);
    GetTextMetricsW(dc, metrics);
    words("metrics", metrics, 15);
    GetGlyphIndicesW(dc, text, 22, glyphs, 0);
    for (i = 0; i < 22; i++) {
        sized(dc, glyphs[i], 1); /* GGO_BITMAP */
        sized(dc, glyphs[i], 6); /* GGO_GRAY8_BITMAP */
        fill(widths, 0, 3);
        GetCharABCWidthsI(dc, glyphs[i], 1, NULL, widths);
        words("abc", widths, 3);
        glyph_data(glyphs[i]);
    }
    plain_font("Release", 2);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    one_face(16, 400, L"MS Gothic");
    one_face(-20, 400, L"Verdana");
    one_face(32, 400, L"Microsoft Sans Serif");
    placed(16, L"MS Gothic");
    placed(-20, L"Verdana");
    placed(32, L"Microsoft Sans Serif");
    placed(-13, L"Segoe UI");
    put("d3dxglyph: end\r\n");
    ExitProcess(42);
}
