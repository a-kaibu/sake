/*
 * D3DXLoadSurfaceFromMemory (d3dx9_35.dll) が面の何を呼び、画素をどう直すか。
 *
 * 自作の面 (GetDesc・LockRect・UnlockRect だけに答える) を渡し、呼ばれた方法と、書かれたバイトを書く。
 */
#include "out.h"
#include "guard.h"

typedef long HRESULT;
typedef unsigned char BYTE;
typedef struct {
    long left, top, right, bottom;
} RECT;

IMPORT HRESULT WINAPI D3DXLoadSurfaceFromMemory(void *surface, const void *palette, const RECT *to, const void *memory, DWORD format,
    DWORD pitch, const void *source_palette, const RECT *from, DWORD filter, DWORD key);

enum { A8R8G8B8 = 21, X8R8G8B8 = 22, R5G6B5 = 23, X1R5G5B5 = 24, A1R5G5B5 = 25, A4R4G4B4 = 26, R8G8B8 = 20, A8 = 28, L8 = 50, A8L8 = 51,
    X4R4G4B4 = 30, A8B8G8R8 = 32, X8B8G8R8 = 33, P8 = 41 };
enum { NONE = 1, POINT = 2, LINEAR = 3, TRIANGLE = 4, BOX = 5 };
#define DITHER 0x80000u
#define DEFAULT 0xFFFFFFFFu

static DWORD format_now, width_now, height_now, pitch_now, logging;
static BYTE bits[1024];

static void note(const char *name) {
    if (logging) {
        put(" ");
        put(name);
    }
}

static HRESULT WINAPI query(void *self, const void *iid, void **found) {
    (void)iid;
    note("QueryInterface");
    *found = self;
    return 0;
}

static DWORD WINAPI add_ref(void *self) {
    (void)self;
    note("AddRef");
    return 2;
}

static DWORD WINAPI release(void *self) {
    (void)self;
    note("Release");
    return 1;
}

static HRESULT WINAPI get_device(void *self, void **to) {
    (void)self;
    note("GetDevice");
    *to = NULL;
    return (HRESULT)0x8876086C;
}

static HRESULT WINAPI get_container(void *self, const void *iid, void **to) {
    (void)self;
    (void)iid;
    note("GetContainer");
    *to = NULL;
    return (HRESULT)0x80004002;
}

static HRESULT desc_refusal;

static HRESULT WINAPI get_desc(void *self, DWORD *to) {
    (void)self;
    note("GetDesc");
    if (desc_refusal) {
        return desc_refusal;
    }
    to[0] = format_now;
    to[1] = 1;
    to[2] = 0;
    to[3] = 2;
    to[4] = 0;
    to[5] = 0;
    to[6] = width_now;
    to[7] = height_now;
    return 0;
}

static DWORD bytes_of(DWORD format) {
    switch (format) {
    case A8R8G8B8:
    case X8R8G8B8:
    case A8B8G8R8:
    case X8B8G8R8:
        return 4;
    case R8G8B8:
        return 3;
    case A8:
    case L8:
    case P8:
        return 1;
    default:
        return 2;
    }
}

static HRESULT WINAPI lock_rect(void *self, DWORD *locked, const RECT *rect, DWORD flags) {
    (void)self;
    note("LockRect");
    if (logging) {
        if (rect) {
            put("(");
            put_hex((DWORD)rect->left);
            put(",");
            put_hex((DWORD)rect->top);
            put(",");
            put_hex((DWORD)rect->right);
            put(",");
            put_hex((DWORD)rect->bottom);
            put(")");
        }
        put("/");
        put_hex(flags);
    }
    locked[0] = pitch_now;
    locked[1] = (DWORD)(bits + (rect ? (DWORD)rect->top * pitch_now + (DWORD)rect->left * bytes_of(format_now) : 0));
    return 0;
}

static HRESULT WINAPI unlock_rect(void *self) {
    (void)self;
    note("UnlockRect");
    return 0;
}

static void *table[17];
static void **surface[1] = {table};

static void put_byte(BYTE value) {
    const char *digits = "0123456789abcdef";
    char text[3];
    text[0] = digits[value >> 4];
    text[1] = digits[value & 15];
    text[2] = 0;
    put(text);
}

static void surface_of(DWORD format, DWORD width, DWORD height) {
    DWORD i;
    format_now = format;
    width_now = width;
    height_now = height;
    pitch_now = width * bytes_of(format) + 4;
    for (i = 0; i < sizeof bits; i++) {
        bits[i] = 0xCD;
    }
}

/* 面の行ごとに、詰め物を除いたバイトを書く。 */
static void dump(void) {
    DWORD x, y;
    for (y = 0; y < height_now; y++) {
        put(" |");
        for (x = 0; x < width_now * bytes_of(format_now); x++) {
            put_byte(bits[y * pitch_now + x]);
        }
    }
    put("\r\n");
}

static void result(HRESULT hr) {
    put(" = ");
    put_hex((DWORD)hr);
    dump();
}

/* 成分の値の違いが分かる画素 (B, G, R, A)。 */
static const BYTE PIXELS[8 * 4] = {
    0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0,
    0x07, 0x0B, 0x0F, 0x10, 0x84, 0x82, 0x81, 0x80, 0x7F, 0x7D, 0x7B, 0x7A, 0xFF, 0x00, 0x80, 0x3C,
};

static const DWORD TARGETS[] = {A8R8G8B8, X8R8G8B8, R8G8B8, R5G6B5, X1R5G5B5, A1R5G5B5, A4R4G4B4, X4R4G4B4, A8, L8, A8L8, A8B8G8R8, X8B8G8R8};
#define COUNT(a) (sizeof a / sizeof a[0])

static void convert(DWORD from, const void *memory, DWORD pitch, DWORD to, DWORD filter, DWORD key) {
    RECT whole = {0, 0, 8, 1};
    surface_of(to, 8, 1);
    put("convert ");
    put_hex(from);
    put(" ");
    put_hex(to);
    put(" ");
    put_hex(filter);
    put(" ");
    put_hex(key);
    result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, memory, from, pitch, NULL, &whole, filter, key));
}

static void arguments(void) {
    RECT whole = {0, 0, 8, 1}, inner = {2, 0, 6, 1}, outside = {0, 0, 9, 1}, empty = {3, 0, 3, 1}, flipped = {6, 0, 2, 1};
    const struct {
        const char *name;
        void *surface;
        const RECT *to;
        const void *memory;
        DWORD format;
        DWORD pitch;
        const RECT *from;
        DWORD filter;
    } cases[] = {
        {"plain", surface, NULL, PIXELS, A8R8G8B8, 32, &whole, NONE},
        {"default", surface, NULL, PIXELS, A8R8G8B8, 32, &whole, DEFAULT},
        {"nosurface", NULL, NULL, PIXELS, A8R8G8B8, 32, &whole, NONE},
        {"nomemory", surface, NULL, NULL, A8R8G8B8, 32, &whole, NONE},
        {"norect", surface, NULL, PIXELS, A8R8G8B8, 32, NULL, NONE},
        {"unknown", surface, NULL, PIXELS, 0, 32, &whole, NONE},
        {"nopitch", surface, NULL, PIXELS, A8R8G8B8, 0, &whole, NONE},
        {"nofilter", surface, NULL, PIXELS, A8R8G8B8, 32, &whole, 0},
        {"badfilter", surface, NULL, PIXELS, A8R8G8B8, 32, &whole, 6},
        {"inner", surface, &inner, PIXELS, A8R8G8B8, 32, &inner, NONE},
        {"moved", surface, &inner, PIXELS, A8R8G8B8, 32, &whole, NONE},
        {"outside.to", surface, &outside, PIXELS, A8R8G8B8, 32, &whole, NONE},
        {"outside.from", surface, NULL, PIXELS, A8R8G8B8, 32, &outside, NONE},
        {"empty.to", surface, &empty, PIXELS, A8R8G8B8, 32, &whole, NONE},
        {"empty.from", surface, NULL, PIXELS, A8R8G8B8, 32, &empty, NONE},
        {"flipped.to", surface, &flipped, PIXELS, A8R8G8B8, 32, &whole, NONE},
    };
    DWORD i;
    for (i = 0; i < COUNT(cases); i++) {
        surface_of(A8R8G8B8, 8, 1);
        put("args ");
        put(cases[i].name);
        logging = 1;
        result(D3DXLoadSurfaceFromMemory(cases[i].surface, NULL, cases[i].to, cases[i].memory, cases[i].format, cases[i].pitch, NULL,
            cases[i].from, cases[i].filter, 0));
        logging = 0;
    }
}

/* 規則の順序を見分ける、0 から 15 までの段と、四ビットの段の間の値。 */
static const BYTE LEVELS[] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 127, 128, 200, 254};

static BYTE solid[8 * 8 * 4];

static void load_solid(const char *name, DWORD to, DWORD value, DWORD filter, const RECT *at) {
    RECT whole = {0, 0, 8, 8};
    DWORD i;
    for (i = 0; i < sizeof solid; i++) {
        solid[i] = (BYTE)value;
    }
    if (at) {
        whole.right = at->right - at->left;
        whole.bottom = at->bottom - at->top;
    }
    surface_of(to, 8, 8);
    put(name);
    put(" ");
    put_hex(to);
    put(" ");
    put_hex(value);
    put(" ");
    put_hex(filter);
    result(D3DXLoadSurfaceFromMemory(surface, NULL, at, solid, A8R8G8B8, 32, NULL, &whole, filter, 0));
}

static void dithered(void) {
    static const DWORD targets[] = {A4R4G4B4, R5G6B5};
    RECT at = {1, 1, 7, 6};
    DWORD i, t;
    for (t = 0; t < COUNT(targets); t++) {
        for (i = 0; i < COUNT(LEVELS); i++) {
            load_solid("dither", targets[t], LEVELS[i], NONE | DITHER, NULL);
        }
    }
    load_solid("dither.at", A4R4G4B4, 8, NONE | DITHER, &at);
    load_solid("dither.at", A4R4G4B4, 8, TRIANGLE | DITHER, &at);
    load_solid("dither.default", A4R4G4B4, 8, DEFAULT, NULL);
    load_solid("dither.point", A4R4G4B4, 8, POINT | DITHER, NULL);
    load_solid("dither.a1", A1R5G5B5, 127, NONE | DITHER, NULL);
    load_solid("dither.l8", L8, 127, NONE | DITHER, NULL);
}

/* 大きさを変える直し方を見分ける、一行の A8 の画素。 */
static const BYTE ROWS[2][8] = {{240, 0, 0, 0, 0, 0, 0, 0}, {13, 200, 77, 150, 33, 255, 90, 5}};
static const DWORD SIZES[][2] = {{4, 8}, {8, 4}, {8, 3}, {3, 8}, {4, 6}, {8, 5}, {5, 8}, {8, 7}, {2, 8}, {8, 1}, {1, 4}};

static void scaled_row(DWORD pattern, DWORD from, DWORD to, DWORD filter) {
    RECT whole = {0, 0, 0, 1};
    whole.right = (long)from;
    surface_of(A8, to, 1);
    put("scale ");
    put_hex(pattern);
    put(" ");
    put_hex(from);
    put(" ");
    put_hex(to);
    put(" ");
    put_hex(filter);
    result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, ROWS[pattern], A8, 8, NULL, &whole, filter, 0));
}

/* 二次元: 4x4 の A8 を 2x2 と 3x3 と 8x8 に。 */
static void scaled_square(DWORD to, DWORD filter) {
    static const BYTE square[16] = {240, 0, 16, 32, 0, 128, 64, 8, 200, 100, 50, 25, 3, 7, 11, 255};
    RECT whole = {0, 0, 4, 4};
    surface_of(A8, to, to);
    put("square ");
    put_hex(to);
    put(" ");
    put_hex(filter);
    result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, square, A8, 4, NULL, &whole, filter, 0));
}

static void scaled(void) {
    static const DWORD filters[] = {NONE, POINT, LINEAR, TRIANGLE, BOX, LINEAR | 0x10000u, TRIANGLE | 0x10000u, TRIANGLE | 0x70000u};
    DWORD f, s, p;
    for (f = 0; f < COUNT(filters); f++) {
        for (s = 0; s < COUNT(SIZES); s++) {
            for (p = 0; p < 2; p++) {
                scaled_row(p, SIZES[s][0], SIZES[s][1], filters[f]);
            }
        }
        scaled_square(2, filters[f]);
        scaled_square(3, filters[f]);
        scaled_square(8, filters[f]);
    }
}

/* 形式が同じときに写すかどうか、矩形の一部を大きさを変えて読むときの端、面の呼び出しの失敗。 */
static void parts(void) {
    static const BYTE grid[6 * 6 * 4] = {
        1, 2, 3, 4, 40, 41, 42, 43, 80, 81, 82, 83, 120, 121, 122, 123, 160, 161, 162, 163, 200, 201, 202, 203,
        9, 10, 11, 12, 50, 51, 52, 53, 90, 91, 92, 93, 130, 131, 132, 133, 170, 171, 172, 173, 210, 211, 212, 213,
        17, 18, 19, 20, 60, 61, 62, 63, 100, 101, 102, 103, 140, 141, 142, 143, 180, 181, 182, 183, 220, 221, 222, 223,
        25, 26, 27, 28, 70, 71, 72, 73, 110, 111, 112, 113, 150, 151, 152, 153, 190, 191, 192, 193, 230, 231, 232, 233,
        33, 34, 35, 36, 75, 76, 77, 78, 115, 116, 117, 118, 155, 156, 157, 158, 195, 196, 197, 198, 235, 236, 237, 238,
        241, 242, 243, 244, 245, 246, 247, 248, 249, 250, 251, 252, 253, 254, 255, 0, 5, 6, 7, 8, 13, 14, 15, 16};
    static const DWORD filters[] = {NONE, POINT, LINEAR, TRIANGLE, LINEAR | 0x10000u, DEFAULT};
    static const DWORD same[] = {X8R8G8B8, X1R5G5B5, X4R4G4B4, A8R8G8B8};
    RECT from = {1, 1, 4, 4}, to = {1, 0, 3, 2}, big = {0, 0, 6, 6}, one = {2, 2, 3, 3}, all = {0, 0, 8, 1};
    DWORD i, f;
    for (i = 0; i < COUNT(filters); i++) {
        DWORD filter = filters[i];
        for (f = 0; f < COUNT(same); f++) {
            surface_of(same[f], 6, 6);
            put("same ");
            put_hex(same[f]);
            put(" ");
            put_hex(filter);
            result(D3DXLoadSurfaceFromMemory(surface, NULL, &big, grid, same[f], 24, NULL, &big, filter, 0));
        }
        surface_of(A8R8G8B8, 4, 4);
        put("part ");
        put_hex(filter);
        result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, grid, A8R8G8B8, 24, NULL, &from, filter, 0));
        surface_of(A8R8G8B8, 4, 4);
        put("part.to ");
        put_hex(filter);
        result(D3DXLoadSurfaceFromMemory(surface, NULL, &to, grid, A8R8G8B8, 24, NULL, &from, filter, 0));
        surface_of(A8R8G8B8, 4, 4);
        put("part.one ");
        put_hex(filter);
        result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, grid, A8R8G8B8, 24, NULL, &one, filter, 0));
    }
    surface_of(X8R8G8B8, 8, 1);
    put("key.x ");
    result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, PIXELS, X8R8G8B8, 32, NULL, &all, NONE, 0xFF563412u));
    surface_of(R5G6B5, 6, 6);
    put("dither565 ");
    result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, grid, A8R8G8B8, 24, NULL, &big, NONE | DITHER, 0));
    surface_of(A8L8, 6, 6);
    put("dither.al ");
    result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, grid, A8R8G8B8, 24, NULL, &big, NONE | DITHER, 0));
    surface_of(99, 8, 1);
    logging = 1;
    put("args destination");
    result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, PIXELS, A8R8G8B8, 32, NULL, &all, NONE, 0));
    surface_of(A8R8G8B8, 8, 1);
    desc_refusal = (HRESULT)0x8876086A;
    put("args desc");
    result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, PIXELS, A8R8G8B8, 32, NULL, &all, NONE, 0));
    desc_refusal = 0;
    put("args whole");
    result(D3DXLoadSurfaceFromMemory(surface, NULL, &all, PIXELS, A8R8G8B8, 32, NULL, &all, NONE, 0));
    logging = 0;
}

/* ディザが隣の画素に依るかを見分ける、8x8 の画素。kind 0 は (8y+x+3) の灰色、1 は成分ごとに 1 ずつ違う、2 は一点だけ違う、
   3 は一行の繰り返し、4 は一列の繰り返し、5 は列で 40 ずつ増える。大きさは width と height。 */
static void probe(DWORD kind, DWORD to, DWORD width, DWORD height) {
    RECT whole = {0, 0, 0, 0};
    DWORD x, y, c;
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 8; x++) {
            for (c = 0; c < 4; c++) {
                DWORD v = kind == 0 ? 8 * y + x + 3 : kind == 1 ? 8 * y + x + 3 + c : kind == 2 ? (x == 3 && y == 2 ? 200u : 11u)
                    : kind == 3 ? 8 * x + 3 : kind == 4 ? 8 * y + 3 : 8 * y + 40 * x + 3 + c;
                solid[(y * 8 + x) * 4 + c] = (BYTE)v;
            }
        }
    }
    whole.right = (long)width;
    whole.bottom = (long)height;
    surface_of(to, width, height);
    put("probe ");
    put_hex(kind);
    put(" ");
    put_hex(to);
    put(" ");
    put_hex(width);
    put(" ");
    put_hex(height);
    result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, solid, A8R8G8B8, 32, NULL, &whole, NONE | DITHER, 0));
}

void entry(void) {
    DWORD f, t;
    static const unsigned short narrow[8] = {0x0000, 0xFFFF, 0x1234, 0x8410, 0x7BEF, 0x001F, 0x07E0, 0xF800};
    static const BYTE single[8] = {0x00, 0xFF, 0x12, 0x80, 0x7F, 0x01, 0xFE, 0x55};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    table[0] = (void *)query;
    table[1] = (void *)add_ref;
    table[2] = (void *)release;
    table[3] = (void *)get_device;
    table[11] = (void *)get_container;
    table[12] = (void *)get_desc;
    table[13] = (void *)lock_rect;
    table[14] = (void *)unlock_rect;
    arguments();
    for (t = 0; t < COUNT(TARGETS); t++) {
        for (f = 0; f < COUNT(TARGETS); f++) {
            DWORD from = TARGETS[f];
            const void *memory = bytes_of(from) == 2 ? (const void *)narrow : bytes_of(from) == 1 ? (const void *)single : (const void *)PIXELS;
            convert(from, memory, 8 * bytes_of(from), TARGETS[t], NONE, 0);
        }
        convert(A8R8G8B8, PIXELS, 32, TARGETS[t], NONE | DITHER, 0);
        convert(A8R8G8B8, PIXELS, 32, TARGETS[t], POINT, 0xFF563412u);
        convert(A8R8G8B8, PIXELS, 32, TARGETS[t], NONE, 0x78563412u);
    }
    dithered();
    scaled();
    parts();
    for (f = 0; f < 5; f++) {
        probe(f, R5G6B5, 8, 8);
        probe(f, A4R4G4B4, 8, 8);
    }
    /* 大きさが同じで形式か色抜きが違うときの、フィルタ。 */
    {
        static const DWORD same_size[] = {LINEAR, TRIANGLE, BOX, TRIANGLE | DITHER, DEFAULT};
        RECT row = {0, 0, 8, 1};
        for (f = 0; f < COUNT(same_size); f++) {
            surface_of(R5G6B5, 8, 1);
            put("same.565 ");
            put_hex(same_size[f]);
            result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, PIXELS, A8R8G8B8, 32, NULL, &row, same_size[f], 0));
            surface_of(A8R8G8B8, 8, 1);
            put("same.key ");
            put_hex(same_size[f]);
            result(D3DXLoadSurfaceFromMemory(surface, NULL, NULL, PIXELS, A8R8G8B8, 32, NULL, &row, same_size[f], 0xFF563412u));
        }
    }
    for (f = 0; f < 6; f += 5) {
        probe(f, R5G6B5, 6, 6);
        probe(f, R5G6B5, 6, 8);
        probe(f, R5G6B5, 8, 6);
        probe(f, R5G6B5, 7, 7);
    }
    probe(5, R5G6B5, 8, 8);
    probe(2, R5G6B5, 6, 6);
    put("d3dxload: end\r\n");
    ExitProcess(42);
}
