/*
 * ID3DXFont (D3DXCreateFontW) が装置とテクスチャに何を呼び、何を書くか。
 *
 * 装置は d3dxsprite.c の偽の物で、テクスチャは作られた大きさと形式を覚え、解くときに 0 でない画素を書く。
 */
#define D3DXFONT
#include "d3dxsprite.c"
#include "gdi.h"

typedef int INT;
typedef unsigned short WCHAR;

typedef struct {
    INT height;
    UINT width;
    UINT weight;
    UINT mips;
    BOOL italic;
    unsigned char charset;
    unsigned char precision;
    unsigned char quality;
    unsigned char pitch;
    WCHAR face[32];
} Description;

IMPORT HRESULT WINAPI D3DXCreateFontW(void *device, INT height, UINT width, UINT weight, UINT mips, BOOL italic,
                                      DWORD charset, DWORD precision, DWORD quality, DWORD pitch, const WCHAR *face,
                                      void **font);
IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, void *metrics);
IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT type);
IMPORT int WINAPI GetObjectW(HGDIOBJ object, int size, void *to);
IMPORT int WINAPI GetMapMode(HDC dc);

#define SIDE 512
#define MADE 4

typedef struct {
    void **table;
    DWORD number;
    DWORD width;
    DWORD height;
    DWORD format;
    DWORD levels;
    DWORD pool;
    DWORD level;
    DWORD pixels[SIDE * SIDE + SIDE * SIDE / 2];
} Made;

static Made made_textures[MADE];
static DWORD made_count;

static void font_texture(DWORD *a) {
    Made *made = &made_textures[made_count % MADE];
    made->table = texture_table;
    made->number = ++made_count;
    made->width = a[0];
    made->height = a[1];
    made->levels = a[2];
    made->format = a[4];
    made->pool = a[5];
    *(void **)a[6] = made;
}

/* 段 `level` の辺。 */
static DWORD side(DWORD whole, DWORD level) {
    return (whole >> level) != 0 ? whole >> level : 1;
}

/* 段 `level` の始まりの画素の番号。 */
static DWORD start_of(const Made *made, DWORD level) {
    DWORD i, at = 0;
    for (i = 0; i < level; i++) {
        at += side(made->width, i) * side(made->height, i);
    }
    return at;
}

/* 0 でない画素のある行を、行の番号、初めの列、そこからの画素で書く。 */
static void shown_level(const Made *made, DWORD level) {
    DWORD width = side(made->width, level), height = side(made->height, level), x, y;
    const DWORD *from = made->pixels + start_of(made, level);
    for (y = 0; y < height; y++) {
        const DWORD *row = from + y * width;
        DWORD first = width, last = 0;
        for (x = 0; x < width; x++) {
            if (row[x] != 0 && row[x] != 0x00FFFFFFu) {
                first = first < x ? first : x;
                last = x;
            }
        }
        if (first < width) {
            put("    row ");
            put_hex(y);
            put(" ");
            put_hex(first);
            for (x = first; x <= last; x++) {
                put(" ");
                put_hex(row[x]);
            }
            put("\r\n");
        }
    }
}

static int font_method(const void *self, DWORD slot, const DWORD *a, DWORD *answer) {
    Made *made = (Made *)self;
    if (slot == 17) { /* GetLevelDesc(level, desc) */
        DWORD *to = (DWORD *)a[1];
        to[0] = made->format;
        to[1] = 3;
        to[2] = 0;
        to[3] = made->pool;
        to[4] = 0;
        to[5] = 0;
        to[6] = side(made->width, a[0]);
        to[7] = side(made->height, a[0]);
        *answer = 0;
        return 1;
    }
    if (slot == 19) { /* LockRect(level, locked, rect, flags) */
        DWORD *locked = (DWORD *)a[1];
        const DWORD *rect = (const DWORD *)a[2];
        DWORD width = side(made->width, a[0]), at = start_of(made, a[0]);
        if (made->width > SIDE || made->height > SIDE) {
            *answer = 0x8007000Eu;
            return 1;
        }
        if (rect != NULL) {
            words("rect", rect, 4);
            at += rect[1] * width + rect[0];
        }
        made->level = a[0];
        locked[0] = width * 4;
        locked[1] = (DWORD)(made->pixels + at);
        *answer = 0;
        return 1;
    }
    if (slot == 20) { /* UnlockRect */
        shown_level(made, a[0]);
        *answer = 0;
        return 1;
    }
    if (slot == 13) { /* GetLevelCount */
        *answer = made->levels;
        return 1;
    }
    return 0;
}

typedef HRESULT(WINAPI *FONT_OUT)(void *, void *);
typedef HRESULT(WINAPI *PRELOAD)(void *, UINT, UINT);
typedef HRESULT(WINAPI *GLYPH)(void *, UINT, void **, void *, void *);
typedef HRESULT(WINAPI *PRELOAD_TEXT)(void *, const WCHAR *, INT);
typedef INT(WINAPI *DRAW_TEXT)(void *, void *, const WCHAR *, INT, void *, DWORD, DWORD);

static void *font;

static void queried(void) {
    Description description;
    DWORD metrics[15];
    DWORD logical[23];
    void *dc = NULL;
    void *held = NULL;
    said("GetDevice", METHOD(font, 3, FONT_OUT)(font, &held));
    put(held == (void *)&device ? "same device\r\n" : "other device\r\n");
    said("GetDescW", METHOD(font, 5, FONT_OUT)(font, &description));
    words("description", (const DWORD *)&description, 8);
    fill(metrics, 0, 15);
    put("GetTextMetricsW = ");
    put_hex((DWORD)((BOOL(WINAPI *)(void *, void *))(*(void ***)font)[7])(font, metrics));
    put("\r\n");
    words("metrics", metrics, 15);
    dc = ((void *(WINAPI *)(void *))(*(void ***)font)[8])(font);
    put(dc != NULL ? "dc\r\n" : "no dc\r\n");
    put("map mode ");
    put_hex((DWORD)GetMapMode(dc));
    put("\r\n");
    fill(logical, 0, 23);
    GetObjectW(GetCurrentObject(dc, 6), 92, logical);
    words("selected", logical, 7);
}

static void glyphs(void) {
    static const WCHAR text[] = L"Ag i";
    DWORD box[4], cell[2], rect[4];
    void *texture = NULL;
    UINT glyph;
    said("PreloadCharacters", METHOD(font, 10, PRELOAD)(font, 'A', 'B'));
    said("PreloadTextW", METHOD(font, 13, PRELOAD_TEXT)(font, text, -1));
    for (glyph = 36; glyph < 38; glyph++) {
        fill(box, 0, 4);
        fill(cell, 0, 2);
        texture = NULL;
        said("GetGlyphData", METHOD(font, 9, GLYPH)(font, glyph, &texture, box, cell));
        put(texture != NULL ? "texture\r\n" : "no texture\r\n");
        words("box", box, 4);
        words("cell", cell, 2);
    }
    rect[0] = 10;
    rect[1] = 20;
    rect[2] = 300;
    rect[3] = 200;
    put("DrawTextW calc = ");
    put_hex((DWORD)METHOD(font, 15, DRAW_TEXT)(font, NULL, text, -1, rect, 0x400, 0xFFFFFFFFu));
    put("\r\n");
    words("rect", rect, 4);
    put("DrawTextW = ");
    put_hex((DWORD)METHOD(font, 15, DRAW_TEXT)(font, NULL, text, -1, rect, 0, 0xFF00FF00u));
    put("\r\n");
}

static void plain_font(const char *what, DWORD slot) {
    said(what, (HRESULT)METHOD(font, slot, PLAIN)(font));
}

static void one_font(INT height, UINT weight, UINT mips, DWORD quality, const WCHAR *face) {
    made_count = 0;
    vertex_made = 0;
    block_made = 0;
    index_made = 0;
    font = NULL;
    said("Create", D3DXCreateFontW(&device, height, 0, weight, mips, 0, 1, 0, quality, 0, face, &font));
    if (font == NULL) {
        return;
    }
    queried();
    glyphs();
    said("OnLostDevice", (HRESULT)METHOD(font, 16, PLAIN)(font));
    said("OnResetDevice", (HRESULT)METHOD(font, 17, PLAIN)(font));
    plain_font("AddRef", 1);
    plain_font("Release", 2);
    plain_font("Release", 2);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4; /* 能力: テクスチャは 4096 まで、2 の冪の制限なし。 */
    one_font(14, 400, 1, 0, L"Arial");
    one_font(-24, 700, 0, 4, L"Tahoma");
    one_font(32, 400, 1, 3, L"Arial");
    put("d3dxfont: end\r\n");
    ExitProcess(42);
}
