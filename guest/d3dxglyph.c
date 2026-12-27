/*
 * ID3DXFont の字のテクスチャ。d3dxfont.c の偽の装置を使う。
 *
 * GetGlyphData の答えと字のテクスチャに書く画素を並べる。d3dxpreload.c は D3DXPRELOAD を定めてこのファイルを読み、
 * Preload の関数が装置に呼ぶ方法を並べる。
 */
#define D3DXGLYPH
#include "d3dxfont.c"

typedef HRESULT(WINAPI *PRELOAD)(void *, UINT, UINT);
typedef HRESULT(WINAPI *GLYPH)(void *, UINT, void **, void *, void *);
typedef HRESULT(WINAPI *PRELOAD_TEXT_A)(void *, const char *, INT);
typedef HRESULT(WINAPI *PRELOAD_TEXT_W)(void *, const WCHAR *, INT);

IMPORT DWORD WINAPI GetGlyphIndicesW(HDC dc, const WCHAR *text, int count, unsigned short *glyphs, DWORD flags);

/* テクスチャの番号と、左上、右下の隅、下の端の画素。 */
static void corners(const Made *made) {
    DWORD seen[4];
    seen[0] = made->number;
    seen[1] = made->pixels[0];
    seen[2] = made->pixels[made->width * made->height - 1];
    seen[3] = made->pixels[made->width * (made->height - 1)];
    words("corners", seen, 4);
}

static void glyph_data(UINT glyph) {
    DWORD box[4], cell[2];
    void *texture = NULL;
    fill(box, 0, 4);
    fill(cell, 0, 2);
    said("GetGlyphData", METHOD(font, 9, GLYPH)(font, glyph, &texture, box, cell));
    put(texture != NULL ? "texture\r\n" : "no texture\r\n");
    words("box", box, 4);
    words("cell", cell, 2);
    if (texture != NULL) {
        corners((const Made *)texture);
    }
}

/* 作ったテクスチャの画素を書き出して、フォントを解放する。UnlockRect のたびに書くと長くなるので、ここでまとめて書く。 */
static void released(void) {
    DWORD i;
    hidden = 0;
    for (i = 0; i < made_count && i < MADE; i++) {
        put("texture ");
        put_hex(made_textures[i].number);
        put("\r\n");
        shown_level(&made_textures[i], 0);
    }
    hidden = 1;
    plain_font("Release", 2);
}

static int created(INT height, const WCHAR *face) {
    made_count = 0;
    vertex_made = 0;
    block_made = 0;
    index_made = 0;
    font = NULL;
    said("Create", D3DXCreateFontW(&device, height, 0, 400, 1, 0, 1, 0, 0, 0, face, &font));
    return font != NULL;
}

#ifndef D3DXPRELOAD
/* 字の置き方: 一字ずつ GetGlyphData で読み込む。 */
static void placed(INT height, const WCHAR *face) {
    static const WCHAR text[] = L"ABIJMWijl.,'-_mw1fgy@| ";
    unsigned short glyphs[23];
    DWORD i;
    void *dc;
    if (!created(height, face)) {
        return;
    }
    dc = ((void *(WINAPI *)(void *))(*(void ***)font)[8])(font);
    GetGlyphIndicesW(dc, text, 23, glyphs, 0);
    for (i = 0; i < 23; i++) {
        glyph_data(glyphs[i]);
    }
    glyph_data(glyphs[0]);
    released();
}

#else
/* 読み込む四つの関数の順と、引数の端。 */
static void preloads(void) {
    static const WCHAR text[] = L"Ag iA";
    DWORD i;
    void *dc;
    unsigned short glyphs[5];
    if (!created(16, L"MS Gothic")) {
        return;
    }
    dc = ((void *(WINAPI *)(void *))(*(void ***)font)[8])(font);
    GetGlyphIndicesW(dc, text, 5, glyphs, 0);
    words("indices", (const DWORD *)glyphs, 2);
    said("PreloadTextW NULL", METHOD(font, 13, PRELOAD_TEXT_W)(font, NULL, -1));
    said("PreloadTextW 0", METHOD(font, 13, PRELOAD_TEXT_W)(font, text, 0));
    said("PreloadTextA NULL", METHOD(font, 12, PRELOAD_TEXT_A)(font, NULL, -1));
    said("PreloadTextW 2", METHOD(font, 13, PRELOAD_TEXT_W)(font, text, 2));
    said("PreloadTextW", METHOD(font, 13, PRELOAD_TEXT_W)(font, text, -1));
    said("PreloadTextA", METHOD(font, 12, PRELOAD_TEXT_A)(font, "xiy", -1));
    said("PreloadCharacters", METHOD(font, 10, PRELOAD)(font, 'B', 'D'));
    said("PreloadCharacters again", METHOD(font, 10, PRELOAD)(font, 'A', 'B'));
    said("PreloadCharacters reversed", METHOD(font, 10, PRELOAD)(font, 'F', 'E'));
    said("PreloadGlyphs reversed", METHOD(font, 11, PRELOAD)(font, 9, 8));
    for (i = 0; i < 2; i++) {
        said("GetGlyphData NULL", METHOD(font, 9, GLYPH)(font, glyphs[i * 2], NULL, NULL, NULL));
    }
    /* 面の字でない番号 0 と、埋め込みのビットマップの無いことのある番号。 */
    for (i = 0; i < 3; i++) {
        glyph_data(i);
    }
    released();
}

/* テクスチャが満ちた後。升目が 64 の書体は 1 枚に 16 字。 */
static void overflowed(void) {
    DWORD i;
    if (!created(-40, L"Verdana")) {
        return;
    }
    for (i = 3; i <= 21; i++) {
        glyph_data(i);
    }
    released();
}

#endif

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    hidden = 1;
#ifndef D3DXPRELOAD
    placed(16, L"MS Gothic");
    placed(-20, L"Verdana");
    placed(-13, L"Segoe UI");
#else
    preloads();
    overflowed();
#endif
    put("d3dxglyph: end\r\n");
    ExitProcess(42);
}
