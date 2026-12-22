/*
 * uxtheme の描画のバッファ (BeginBufferedPaint・EndBufferedPaint・GetBufferedPaintDC・GetBufferedPaintTargetDC・
 * GetBufferedPaintTargetRect・GetBufferedPaintBits・BufferedPaintClear・BufferedPaintSetAlpha・BufferedPaintInit・
 * BufferedPaintUnInit) を問うゲスト。
 *
 * 写す先は 16x8 の 32 ビットの DIB セクションを選んだメモリ DC で、画素 (x, y) は 0x<y><x>4080 の形。四つの形 (BP_BUFFERFORMAT)
 * と BP_PAINTPARAMS の印・除く四角・混ぜ方を変え、バッファの DC の属性、ビットマップの形、始めの画素、終わった後の写す先の
 * 画素を書く。画素の行は同じ値の続きを `<値>x<数>` にまとめる。バッファの始めの画素は、前に使ったバッファの中身が残りうるので、
 * BPPF_ERASE を付けたときと、プロセスで最初のバッファだけで書く。
 */
#include "out.h"
#include "gdi.h"
#include "rows.h"

typedef struct {
    BYTE op;
    BYTE flags;
    BYTE alpha;
    BYTE format;
} BLENDFUNCTION;
typedef struct {
    DWORD size;
    DWORD flags;
    const RECT *exclude;
    const BLENDFUNCTION *blend;
} PAINTPARAMS;
typedef struct {
    BITMAP bitmap;
    BITMAPINFOHEADER header;
    DWORD fields[3];
    HANDLE section;
    DWORD offset;
} DIBSECTION;

IMPORT HANDLE WINAPI BeginBufferedPaint(HDC target, const RECT *rect, int format, const PAINTPARAMS *params, HDC *dc);
IMPORT LONG WINAPI EndBufferedPaint(HANDLE paint, BOOL update);
IMPORT HDC WINAPI GetBufferedPaintDC(HANDLE paint);
IMPORT HDC WINAPI GetBufferedPaintTargetDC(HANDLE paint);
IMPORT LONG WINAPI GetBufferedPaintTargetRect(HANDLE paint, RECT *rect);
IMPORT LONG WINAPI GetBufferedPaintBits(HANDLE paint, DWORD **bits, int *row);
IMPORT LONG WINAPI BufferedPaintClear(HANDLE paint, const RECT *rect);
IMPORT LONG WINAPI BufferedPaintSetAlpha(HANDLE paint, const RECT *rect, BYTE alpha);
IMPORT LONG WINAPI BufferedPaintInit(void);
IMPORT LONG WINAPI BufferedPaintUnInit(void);

IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT type);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *rect);
IMPORT int WINAPI GetClipRgn(HDC dc, HRGN region);
IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);
IMPORT COLORREF WINAPI GetTextColor(HDC dc);
IMPORT COLORREF WINAPI GetBkColor(HDC dc);
IMPORT int WINAPI GetBkMode(HDC dc);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);

#define MARK 1234u
#define OBJ_BITMAP 7u
#define WIDTH 16
#define HEIGHT 8
#define BPPF_ERASE 1u
#define BPPF_NOCLIP 2u
#define BPPF_NONCLIENT 4u

static HDC target;
static DWORD *pixels;
static const RECT AREA = {3, 2, 13, 6};

static void value(const char *name, DWORD v) {
    put(" ");
    put(name);
    put("=");
    put_hex(v);
}

static void newline(void) {
    put("\r\n");
}

static void answer(const char *name, DWORD v) {
    DWORD error = GetLastError();
    put(name);
    value("answer", v);
    if (error != MARK) {
        value("error", error);
    }
    newline();
    SetLastError(MARK);
}

static void rect(const char *name, const RECT *r) {
    put(" ");
    put(name);
    value("l", (DWORD)r->left);
    value("t", (DWORD)r->top);
    value("r", (DWORD)r->right);
    value("b", (DWORD)r->bottom);
}

static void paint_target(void) {
    int x;
    int y;
    GdiFlush();
    for (y = 0; y < HEIGHT; y++) {
        for (x = 0; x < WIDTH; x++) {
            pixels[y * WIDTH + x] = ((DWORD)y << 28) | ((DWORD)x << 16) | 0x4080u;
        }
    }
}

static void show_target(const char *name) {
    GdiFlush();
    rows(name, pixels, WIDTH, WIDTH, HEIGHT);
}

/* バッファの DC の属性とビットマップの形。 */
static void shape(HANDLE paint, HDC dc) {
    DIBSECTION section;
    RECT r;
    POINT p;
    HRGN region;
    DWORD *bits = (DWORD *)0x1234;
    int row = 0x5678;
    int got;
    LONG result;
    HGDIOBJ bitmap = GetCurrentObject(dc, OBJ_BITMAP);
    unsigned char *raw = (unsigned char *)&section;
    DWORD i;
    for (i = 0; i < sizeof(section); i++) {
        raw[i] = 0;
    }
    got = GetObjectA(bitmap, sizeof(section), &section);
    put(" bitmap");
    value("got", (DWORD)got);
    value("type", (DWORD)section.bitmap.type);
    value("w", (DWORD)section.bitmap.width);
    value("h", (DWORD)section.bitmap.height);
    value("bytes", (DWORD)section.bitmap.width_bytes);
    value("planes", section.bitmap.planes);
    value("bpp", section.bitmap.bits_pixel);
    value("bits", section.bitmap.bits != NULL);
    if (got == (int)sizeof(section)) {
        value("head", section.header.size);
        value("biw", (DWORD)section.header.width);
        value("bih", (DWORD)section.header.height);
        value("bpp", section.header.bit_count);
        value("compression", section.header.compression);
        value("image", section.header.size_image);
        value("used", section.header.clr_used);
        value("section", section.section != NULL);
    }
    newline();
    SetLastError(MARK);
    result = GetBufferedPaintBits(paint, &bits, &row);
    put(" bits");
    value("answer", (DWORD)result);
    put(bits == (DWORD *)0x1234 ? " kept" : bits == NULL ? " null" : bits == section.bitmap.bits ? " same" : " other");
    value("row", (DWORD)row);
    value("error", GetLastError());
    newline();
    put(" dc");
    value("type", GetObjectType(dc));
    put(GetBufferedPaintDC(paint) == dc ? " same" : " other");
    put(GetBufferedPaintTargetDC(paint) == target ? " target" : " other");
    value("text", GetTextColor(dc));
    value("back", GetBkColor(dc));
    value("mode", (DWORD)GetBkMode(dc));
    newline();
    r.left = r.top = r.right = r.bottom = 0x77;
    result = GetBufferedPaintTargetRect(paint, &r);
    value("area", (DWORD)result);
    rect("", &r);
    newline();
    got = GetClipBox(dc, &r);
    value("clipbox", (DWORD)got);
    rect("", &r);
    region = CreateRectRgn(0, 0, 1, 1);
    value("cliprgn", (DWORD)GetClipRgn(dc, region));
    DeleteObject(region);
    newline();
    SetWindowOrgEx(dc, 0, 0, &p);
    value("winx", (DWORD)p.x);
    value("winy", (DWORD)p.y);
    SetWindowOrgEx(dc, p.x, p.y, NULL);
    SetViewportOrgEx(dc, 0, 0, &p);
    value("viewx", (DWORD)p.x);
    value("viewy", (DWORD)p.y);
    SetViewportOrgEx(dc, p.x, p.y, NULL);
    newline();
    SetLastError(MARK);
}

static void show_buffer(const char *name, HANDLE paint, int height) {
    DWORD *bits = NULL;
    int row = 0;
    GdiFlush();
    if (GetBufferedPaintBits(paint, &bits, &row) == 0 && bits != NULL) {
        rows(name, bits, row, row, height);
    } else {
        put(name);
        put(" no bits\r\n");
    }
}

static void fill(HDC dc, int l, int t, int r, int b, COLORREF color) {
    RECT area;
    HBRUSH brush = CreateSolidBrush(color);
    area.left = l;
    area.top = t;
    area.right = r;
    area.bottom = b;
    FillRect(dc, &area, brush);
    DeleteObject(brush);
}

static HANDLE begin(const char *name, const RECT *area, int format, const PAINTPARAMS *params, HDC *dc) {
    HANDLE paint;
    *dc = (HDC)0x1234;
    SetLastError(MARK);
    paint = BeginBufferedPaint(target, area, format, params, dc);
    put(name);
    value("handle", paint != NULL);
    put(*dc == (HDC)0x1234 ? " kept" : *dc == NULL ? " null" : *dc == target ? " target" : " dc");
    value("error", GetLastError());
    newline();
    SetLastError(MARK);
    return paint;
}

static void refused(const char *name, HDC to, const RECT *area, int format, const PAINTPARAMS *params, BOOL with_dc) {
    HDC dc = (HDC)0x1234;
    HANDLE paint;
    SetLastError(MARK);
    paint = BeginBufferedPaint(to, area, format, params, with_dc ? &dc : NULL);
    put(name);
    value("handle", paint != NULL);
    put(dc == (HDC)0x1234 ? " kept" : dc == NULL ? " null" : " dc");
    value("error", GetLastError());
    newline();
    if (paint != NULL) {
        answer(" end", (DWORD)EndBufferedPaint(paint, FALSE));
    }
}

static void formats(void) {
    static const char *const NAMES[4] = {"compatible", "dib", "topdown", "topdownmono"};
    int format;
    for (format = 0; format < 4; format++) {
        HDC dc;
        PAINTPARAMS params = {sizeof(PAINTPARAMS), BPPF_ERASE, NULL, NULL};
        HANDLE paint;
        paint_target();
        paint = begin(NAMES[format], &AREA, format, &params, &dc);
        if (paint == NULL) {
            continue;
        }
        shape(paint, dc);
        show_buffer(" start", paint, 4);
        /* 論理座標は写す先と同じ。一部は枠の外へ出る。 */
        fill(dc, 4, 3, 7, 5, RGB(0xFF, 0x20, 0x10));
        fill(dc, 10, 5, 16, 8, RGB(0xFF, 0xFF, 0xFF));
        show_buffer(" drawn", paint, 4);
        answer(" end", (DWORD)EndBufferedPaint(paint, TRUE));
        show_target(" target");
    }
}

/* BPPF_*・除く四角・混ぜ方。 */
static void options(void) {
    static const RECT INSIDE = {5, 3, 8, 5};
    static const RECT ACROSS = {0, 0, 5, 4};
    static const RECT NOTHING = {5, 3, 5, 5};
    static const RECT OUTSIDE = {14, 0, 16, 8};
    static const RECT WHOLE = {0, 0, 16, 8};
    static const BLENDFUNCTION HALF = {0, 0, 0x80, 0};
    static const BLENDFUNCTION FULL = {0, 0, 0xFF, 0};
    static const BLENDFUNCTION ZERO = {0, 0, 0, 0};
    static const BLENDFUNCTION PIXEL = {0, 0, 0xFF, 1};
    static const BLENDFUNCTION PIXEL_HALF = {0, 0, 0x80, 1};
    static const BLENDFUNCTION BAD_OP = {1, 0, 0x80, 0};
    static const struct {
        const char *name;
        DWORD flags;
        const RECT *exclude;
        const BLENDFUNCTION *blend;
    } CASES[] = {
        {"erase", BPPF_ERASE, NULL, NULL},
        {"noclip", BPPF_ERASE | BPPF_NOCLIP, NULL, NULL},
        {"nonclient", BPPF_ERASE | BPPF_NONCLIENT, NULL, NULL},
        {"flag8", BPPF_ERASE | 8u, NULL, NULL},
        {"inside", BPPF_ERASE, &INSIDE, NULL},
        {"across", BPPF_ERASE, &ACROSS, NULL},
        {"nothing", BPPF_ERASE, &NOTHING, NULL},
        {"outside", BPPF_ERASE, &OUTSIDE, NULL},
        {"whole", BPPF_ERASE, &WHOLE, NULL},
        {"half", BPPF_ERASE, NULL, &HALF},
        {"full", BPPF_ERASE, NULL, &FULL},
        {"zero", BPPF_ERASE, NULL, &ZERO},
        {"pixel", BPPF_ERASE, NULL, &PIXEL},
        {"pixelhalf", BPPF_ERASE, NULL, &PIXEL_HALF},
        {"badop", BPPF_ERASE, NULL, &BAD_OP},
        {"insidehalf", BPPF_ERASE, &INSIDE, &HALF},
    };
    DWORD i;
    for (i = 0; i < sizeof(CASES) / sizeof(CASES[0]); i++) {
        PAINTPARAMS params;
        HDC dc;
        HANDLE paint;
        params.size = sizeof(params);
        params.flags = CASES[i].flags;
        params.exclude = CASES[i].exclude;
        params.blend = CASES[i].blend;
        paint_target();
        paint = begin(CASES[i].name, &AREA, 2, &params, &dc);
        if (paint == NULL) {
            continue;
        }
        if (i < 9u) {
            RECT r;
            HRGN region = CreateRectRgn(0, 0, 1, 1);
            value("clipbox", (DWORD)GetClipBox(dc, &r));
            rect("", &r);
            value("cliprgn", (DWORD)GetClipRgn(dc, region));
            DeleteObject(region);
            newline();
        }
        fill(dc, 0, 0, 9, 8, RGB(0xF0, 0x20, 0x10));
        show_buffer(" drawn", paint, 4);
        answer(" alpha", (DWORD)BufferedPaintSetAlpha(paint, &INSIDE, 0x40));
        show_buffer(" alpha", paint, 4);
        SetLastError(MARK);
        answer(" end", (DWORD)EndBufferedPaint(paint, TRUE));
        show_target(" target");
    }
}

static void clears(int format) {
    static const RECT PART = {4, 3, 8, 5};
    static const RECT ACROSS = {0, 0, 5, 4};
    static const RECT AWAY = {13, 6, 16, 8};
    static const RECT TURNED = {8, 5, 4, 3};
    const RECT *const areas[5] = {&PART, &ACROSS, &AWAY, &TURNED, NULL};
    static const char *const NAMES[5] = {"part", "across", "away", "turned", "all"};
    int i;
    for (i = 0; i < 10; i++) {
        PAINTPARAMS params = {sizeof(PAINTPARAMS), BPPF_ERASE, NULL, NULL};
        HDC dc;
        HANDLE paint;
        put(i < 5 ? "clear." : "setalpha.");
        paint_target();
        paint = begin(NAMES[i % 5], &AREA, format, &params, &dc);
        if (paint == NULL) {
            continue;
        }
        fill(dc, 0, 0, 16, 8, RGB(0xFF, 0xFF, 0xFF));
        SetLastError(MARK);
        answer(" answer", (DWORD)(i < 5 ? BufferedPaintClear(paint, areas[i % 5]) : BufferedPaintSetAlpha(paint, areas[i % 5], 0x7F)));
        show_buffer(" buffer", paint, 4);
        SetLastError(MARK);
        answer(" end", (DWORD)EndBufferedPaint(paint, TRUE));
        show_target(" target");
    }
}

static void moved_target(void) {
    PAINTPARAMS params = {sizeof(PAINTPARAMS), BPPF_ERASE, NULL, NULL};
    HDC dc;
    HANDLE paint;
    SetViewportOrgEx(target, 2, 1, NULL);
    IntersectClipRect(target, 0, 0, 9, 5);
    SetTextColor(target, RGB(1, 2, 3));
    SetBkMode(target, 1);
    paint_target();
    paint = begin("moved", &AREA, 2, &params, &dc);
    if (paint != NULL) {
        shape(paint, dc);
        fill(dc, 0, 0, 16, 8, RGB(0, 0x80, 0xFF));
        SetLastError(MARK);
        answer(" end", (DWORD)EndBufferedPaint(paint, TRUE));
        show_target(" target");
    }
    SelectClipRgn(target, NULL);
    SetViewportOrgEx(target, 0, 0, NULL);
    SetTextColor(target, 0);
    SetBkMode(target, 2);
}

static void nested(void) {
    PAINTPARAMS params = {sizeof(PAINTPARAMS), BPPF_ERASE, NULL, NULL};
    HDC outer_dc;
    HDC inner_dc;
    HANDLE outer;
    HANDLE inner;
    paint_target();
    outer = begin("outer", &AREA, 2, &params, &outer_dc);
    inner = begin("inner", &AREA, 2, &params, &inner_dc);
    put(" different");
    value("handle", outer != inner);
    value("dc", outer_dc != inner_dc);
    newline();
    fill(outer_dc, 0, 0, 16, 8, RGB(0x11, 0x11, 0x11));
    fill(inner_dc, 0, 0, 16, 8, RGB(0x22, 0x22, 0x22));
    answer(" endouter", (DWORD)EndBufferedPaint(outer, FALSE));
    show_target(" target");
    answer(" endinner", (DWORD)EndBufferedPaint(inner, TRUE));
    show_target(" target");
}

static void nulls(void) {
    static const RECT EMPTY = {3, 2, 3, 6};
    static const RECT FLAT = {3, 2, 13, 2};
    static const RECT TURNED = {13, 6, 3, 2};
    static const RECT BEYOND = {-2, -1, 20, 12};
    PAINTPARAMS params = {sizeof(PAINTPARAMS), 0, NULL, NULL};
    PAINTPARAMS small = {sizeof(PAINTPARAMS) - 4u, 0, NULL, NULL};
    PAINTPARAMS none = {0, 0, NULL, NULL};
    RECT r = {0x77, 0x77, 0x77, 0x77};
    DWORD *bits = (DWORD *)0x1234;
    int row = 0x5678;
    HDC dc;
    HANDLE paint;
    refused("plain", target, &AREA, 2, NULL, TRUE);
    refused("params", target, &AREA, 2, &params, TRUE);
    refused("small", target, &AREA, 2, &small, TRUE);
    refused("none", target, &AREA, 2, &none, TRUE);
    refused("nodc", target, &AREA, 2, NULL, FALSE);
    refused("notarget", NULL, &AREA, 2, NULL, TRUE);
    refused("noarea", target, NULL, 2, NULL, TRUE);
    refused("empty", target, &EMPTY, 2, NULL, TRUE);
    refused("flat", target, &FLAT, 2, NULL, TRUE);
    refused("turned", target, &TURNED, 2, NULL, TRUE);
    refused("beyond", target, &BEYOND, 2, NULL, TRUE);
    refused("format4", target, &AREA, 4, NULL, TRUE);
    refused("format-1", target, &AREA, -1, NULL, TRUE);
    SetLastError(MARK);
    answer("null.dc", (DWORD)GetBufferedPaintDC(NULL));
    answer("null.target", (DWORD)GetBufferedPaintTargetDC(NULL));
    answer("null.area", (DWORD)GetBufferedPaintTargetRect(NULL, &r));
    value("l", (DWORD)r.left);
    newline();
    SetLastError(MARK);
    answer("null.bits", (DWORD)GetBufferedPaintBits(NULL, &bits, &row));
    value("bits", (DWORD)bits);
    value("row", (DWORD)row);
    newline();
    SetLastError(MARK);
    answer("null.clear", (DWORD)BufferedPaintClear(NULL, NULL));
    answer("null.alpha", (DWORD)BufferedPaintSetAlpha(NULL, NULL, 1));
    answer("null.end", (DWORD)EndBufferedPaint(NULL, TRUE));
    paint = begin("pointers", &AREA, 2, NULL, &dc);
    answer(" area", (DWORD)GetBufferedPaintTargetRect(paint, NULL));
    answer(" bits", (DWORD)GetBufferedPaintBits(paint, NULL, &row));
    answer(" row", (DWORD)GetBufferedPaintBits(paint, &bits, NULL));
    answer(" both", (DWORD)GetBufferedPaintBits(paint, NULL, NULL));
    answer(" end", (DWORD)EndBufferedPaint(paint, FALSE));
}

void entry(void) {
    BITMAPINFOHEADER header = {sizeof(BITMAPINFOHEADER), WIDTH, -HEIGHT, 1, 32, BI_RGB, 0, 0, 0, 0, 0};
    HBITMAP bitmap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bufpaint: start\r\n");
    target = CreateCompatibleDC(NULL);
    bitmap = CreateDIBSection(target, &header, DIB_RGB_COLORS, (LPVOID *)&pixels, NULL, 0);
    SelectObject(target, bitmap);
    SetLastError(MARK);
    {
        /* BufferedPaintInit の前の、プロセスで最初のバッファ。 */
        HDC dc;
        HANDLE paint;
        paint_target();
        paint = begin("first", &AREA, 2, NULL, &dc);
        shape(paint, dc);
        show_buffer(" start", paint, 4);
        answer(" end", (DWORD)EndBufferedPaint(paint, FALSE));
        show_target(" target");
    }
    answer("uninit", (DWORD)BufferedPaintUnInit());
    answer("init", (DWORD)BufferedPaintInit());
    answer("init", (DWORD)BufferedPaintInit());
    formats();
    options();
    clears(2);
    clears(3);
    moved_target();
    nested();
    nulls();
    answer("uninit", (DWORD)BufferedPaintUnInit());
    answer("uninit", (DWORD)BufferedPaintUnInit());
    answer("uninit", (DWORD)BufferedPaintUnInit());
    put("bufpaint: end\r\n");
    ExitProcess(42);
}
