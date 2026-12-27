/*
 * D3DXCreateFontW が装置に何を呼ぶかと、ID3DXFont の問い合わせの答え。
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
IMPORT HRESULT WINAPI D3DXCreateFontA(void *device, INT height, UINT width, UINT weight, UINT mips, BOOL italic,
                                      DWORD charset, DWORD precision, DWORD quality, DWORD pitch, const char *face,
                                      void **font);
IMPORT HRESULT WINAPI D3DXCreateFontIndirectA(void *device, const void *description, void **font);
IMPORT HRESULT WINAPI D3DXCreateFontIndirectW(void *device, const void *description, void **font);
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
/* 0 でなければ、UnlockRect で画素を書き出さない。 */
static int hidden;

static void shown_level(const Made *made, DWORD level) {
    DWORD width = side(made->width, level), height = side(made->height, level), x, y;
    const DWORD *from = made->pixels + start_of(made, level);
    for (y = 0; y < height && !hidden; y++) {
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

static void *font;

static void plain_font(const char *what, DWORD slot) {
    said(what, (HRESULT)METHOD(font, slot, PLAIN)(font));
}

#ifndef D3DXGLYPH
/* 名前の無いフォントと無い名前のフォントは、GDI の代わりの書体の寸法を聞かない。 */
static int with_metrics = 1;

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
    if (with_metrics) {
        fill(metrics, 0, 15);
        put("GetTextMetricsW = ");
        put_hex((DWORD)((BOOL(WINAPI *)(void *, void *))(*(void ***)font)[7])(font, metrics));
        put("\r\n");
        words("metrics", metrics, 15);
    }
    dc = ((void *(WINAPI *)(void *))(*(void ***)font)[8])(font);
    put(dc != NULL ? "dc\r\n" : "no dc\r\n");
    put("map mode ");
    put_hex((DWORD)GetMapMode(dc));
    put("\r\n");
    fill(logical, 0, 23);
    GetObjectW(GetCurrentObject(dc, 6), 92, logical);
    words("selected", logical, 7);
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
    said("OnLostDevice", (HRESULT)METHOD(font, 16, PLAIN)(font));
    said("OnResetDevice", (HRESULT)METHOD(font, 17, PLAIN)(font));
    plain_font("AddRef", 1);
    plain_font("Release", 2);
    plain_font("Release", 2);
}

/* IUnknown、ID3DXFont、ほかの IID。 */
static void asked_interfaces(void) {
    static const DWORD ids[3][4] = {{0, 0, 0x000000C0u, 0x46000000u},
                                    {0xD79DBB70u, 0x4D365F21u, 0x52FFC2BBu, 0xDC3C215Cu},
                                    {0xD79DBB71u, 0x4D365F21u, 0x52FFC2BBu, 0xDC3C215Cu}};
    DWORD i;
    for (i = 0; i < 3; i++) {
        void *got = (void *)&device;
        said("QueryInterface", METHOD(font, 0, WORLD)(font, ids[i], &got));
        put(got == font ? "same font\r\n" : got == NULL ? "null\r\n" : "other\r\n");
        if (got == font) {
            plain_font("Release", 2);
        }
    }
}

/* ANSI の問い合わせ。 */
static void queried_ansi(void) {
    DWORD description[14];
    DWORD metrics[14];
    fill(description, 0xAAAAAAAAu, 14);
    said("GetDescA", METHOD(font, 4, FONT_OUT)(font, description));
    words("description", description, 14);
    if (!with_metrics) {
        return;
    }
    fill(metrics, 0, 14);
    put("GetTextMetricsA = ");
    put_hex((DWORD)((BOOL(WINAPI *)(void *, void *))(*(void ***)font)[6])(font, metrics));
    put("\r\n");
    words("metrics", metrics, 14);
}

static void finished(HRESULT hr) {
    said("Create", hr);
    if (font != NULL) {
        queried();
        queried_ansi();
        plain_font("Release", 2);
        font = NULL;
    }
}

static void other_creations(void) {
    static const struct {
        INT height;
        UINT width, weight, mips;
        BOOL italic;
        unsigned char charset, precision, quality, pitch;
        char face[32];
    } narrow = {-20, 0, 400, 2, 0, 0, 3, 1, 2, "Verdana"};
    static const Description wide = {-13, 0, 400, 3, 0, 1, 0, 5, 0, L"MS Gothic"};
    void *held = NULL;
    finished(D3DXCreateFontA(&device, -16, 0, 400, 1, 0, 1, 0, 0, 0, "Verdana", &font));
    finished(D3DXCreateFontIndirectA(&device, &narrow, &font));
    finished(D3DXCreateFontIndirectW(&device, &wide, &font));
    with_metrics = 0;
    finished(D3DXCreateFontW(&device, 0, 0, 0, 1, 0, 0, 0, 0, 0, L"", &font));
    finished(D3DXCreateFontW(&device, 12, 0, 400, 1, 0, 1, 0, 0, 0, L"No Such Face", &font));
    with_metrics = 1;
    said("Create no device", D3DXCreateFontW(NULL, 12, 0, 400, 1, 0, 1, 0, 0, 0, L"Arial", &held));
    said("Create no out", D3DXCreateFontW(&device, 12, 0, 400, 1, 0, 1, 0, 0, 0, L"Arial", NULL));
    said("CreateIndirect no description", D3DXCreateFontIndirectW(&device, NULL, &held));
    said("Create", D3DXCreateFontW(&device, 12, 0, 400, 1, 0, 1, 0, 0, 0, L"Arial", &font));
    asked_interfaces();
    said("GetDevice null", METHOD(font, 3, FONT_OUT)(font, NULL));
    said("GetDescW null", METHOD(font, 5, FONT_OUT)(font, NULL));
    said("GetDescA null", METHOD(font, 4, FONT_OUT)(font, NULL));
    plain_font("Release", 2);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4; /* 能力: テクスチャは 4096 まで、2 の冪の制限なし。 */
    one_font(14, 400, 1, 0, L"Arial");
    one_font(-24, 400, 0, 4, L"Verdana");
    one_font(32, 400, 1, 3, L"MS Gothic");
    other_creations();
    put("d3dxfont: end\r\n");
    ExitProcess(42);
}
#endif
