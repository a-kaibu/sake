/*
 * DC の残りの属性の縦断シナリオ (gdi32 の SetDCBrushColor・GetDCBrushColor・SetDCPenColor・GetDCPenColor・SetLayout・
 * GetLayout・GdiSetBatchLimit・GdiGetBatchLimit・SetICMMode・GetDCOrgEx・SetBitmapDimensionEx・
 * GetBitmapDimensionEx・CreateDCW・CreateICA・CreateICW)。
 *
 * - 色の属性: 作ったときの値、前の値、上の 8 ビット、NULL と消した DC と DC でないハンドル、DC_BRUSH と DC_PEN で描いた画素、
 *   SaveDC・RestoreDC で戻るか。
 * - 原点: メモリ DC・画面・場所を決めたウィンドウ (クライアントとウィンドウ全体)。
 */
#include "answer.h"
#include "paint.h"

typedef struct {
    LONG cx;
    LONG cy;
} SIZE;

IMPORT COLORREF WINAPI SetDCBrushColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI GetDCBrushColor(HDC dc);
IMPORT COLORREF WINAPI SetDCPenColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI GetDCPenColor(HDC dc);
IMPORT DWORD WINAPI SetLayout(HDC dc, DWORD layout);
IMPORT DWORD WINAPI GetLayout(HDC dc);
IMPORT DWORD WINAPI GdiSetBatchLimit(DWORD limit);
IMPORT DWORD WINAPI GdiGetBatchLimit(void);
IMPORT int WINAPI SetICMMode(HDC dc, int mode);
IMPORT BOOL WINAPI GetDCOrgEx(HDC dc, POINT *out);
IMPORT BOOL WINAPI SetBitmapDimensionEx(HBITMAP bitmap, int cx, int cy, SIZE *old);
IMPORT BOOL WINAPI GetBitmapDimensionEx(HBITMAP bitmap, SIZE *out);
IMPORT HDC WINAPI CreateDCW(const WORD *driver, const WORD *device, const WORD *port, const void *mode);
IMPORT HDC WINAPI CreateICA(LPCSTR driver, LPCSTR device, LPCSTR port, const void *mode);
IMPORT HDC WINAPI CreateICW(const WORD *driver, const WORD *device, const WORD *port, const void *mode);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int level);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT int WINAPI GetDeviceCaps(HDC dc, int index);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT HWND WINAPI CreateWindowExA(DWORD ex, LPCSTR class_name, LPCSTR name, DWORD style, int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT ATOM WINAPI RegisterClassA(const WNDCLASSA *class_);
IMPORT LRESULT WINAPI DefWindowProcA(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT HINSTANCE WINAPI GetModuleHandleA(LPCSTR name);

#define DC_BRUSH 18
#define DC_PEN 19

static LRESULT CALLBACK proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

static void colors(const char *kind, HDC dc, HDC dead) {
    put(kind);
    put(":\r\n");
    ANSWER(" brush.get", GetDCBrushColor(dc));
    ANSWER(" brush.set", SetDCBrushColor(dc, 0x00123456u));
    ANSWER(" brush.set.high", SetDCBrushColor(dc, 0xFF654321u));
    ANSWER(" brush.set.index", SetDCBrushColor(dc, 0x01000003u));
    ANSWER(" brush.set.invalid", SetDCBrushColor(dc, 0xFFFFFFFFu));
    ANSWER(" brush.back", SetDCBrushColor(dc, 0x00FFFFFFu));
    ANSWER(" brush.after", GetDCBrushColor(dc));
    ANSWER(" pen.get", GetDCPenColor(dc));
    ANSWER(" pen.set", SetDCPenColor(dc, 0x00123456u));
    ANSWER(" pen.set.high", SetDCPenColor(dc, 0xFF654321u));
    ANSWER(" pen.set.index", SetDCPenColor(dc, 0x01000003u));
    ANSWER(" pen.set.invalid", SetDCPenColor(dc, 0xFFFFFFFFu));
    ANSWER(" pen.back", SetDCPenColor(dc, 0));
    ANSWER(" pen.after", GetDCPenColor(dc));
    ANSWER(" brush.dead", SetDCBrushColor(dead, 1));
    ANSWER(" brush.dead.get", GetDCBrushColor(dead));
    ANSWER(" pen.dead", SetDCPenColor(dead, 1));
    ANSWER(" pen.dead.get", GetDCPenColor(dead));
}

/* 上の 8 ビットの全ての値のうち、DC のブラシの色として黒でない画素を描くものを書く。 */
static void kinds(HDC dc, const DWORD *bits, DWORD low) {
    DWORD kind;
    put("draw.kinds:");
    for (kind = 0; kind < 256; kind++) {
        SetDCBrushColor(dc, kind << 24 | low);
        PatBlt(dc, 0, 0, 1, 1, PATCOPY);
        GdiFlush();
        if (bits[0] != 0) {
            put(" ");
            put_hex(kind);
            put("=");
            put_hex(bits[0]);
        }
    }
    put("\r\n");
}

static void drawn(void) {
    static BITMAPINFO256 info;
    static const DWORD odd[] = {0x01000003u, 0x01000030u, 0x02112233u, 0x03112233u, 0xFFFFFFFFu, 0x10FF0003u};
    DWORD *bits = NULL;
    RECT area;
    int i;
    HDC dc = CreateCompatibleDC(NULL);
    HBITMAP dib;
    HGDIOBJ old;
    info.header.size = 40;
    info.header.width = 8;
    info.header.height = -2;
    info.header.planes = 1;
    info.header.bit_count = 32;
    dib = CreateDIBSection(dc, &info, 0, (LPVOID *)&bits, NULL, 0);
    old = SelectObject(dc, dib);
    line("draw.brush.selected", SelectObject(dc, GetStockObject(DC_BRUSH)) != NULL);
    line("draw.pen.selected", SelectObject(dc, GetStockObject(DC_PEN)) != NULL);
    PatBlt(dc, 0, 0, 2, 1, PATCOPY);
    SetDCBrushColor(dc, 0x00102030u);
    PatBlt(dc, 2, 0, 2, 1, PATCOPY);
    SetDCBrushColor(dc, 0x7F405060u);
    PatBlt(dc, 4, 0, 2, 1, PATCOPY);
    ANSWER("draw.save", SaveDC(dc));
    SetDCBrushColor(dc, 0x00708090u);
    SetDCPenColor(dc, 0x00708090u);
    ANSWER("draw.restore", RestoreDC(dc, -1));
    ANSWER("draw.brush.restored", GetDCBrushColor(dc));
    ANSWER("draw.pen.restored", GetDCPenColor(dc));
    PatBlt(dc, 6, 0, 2, 1, PATCOPY);
    MoveToEx(dc, 0, 1, NULL);
    LineTo(dc, 2, 1);
    SetDCPenColor(dc, 0x00A0B0C0u);
    LineTo(dc, 5, 1);
    GdiFlush();
    words("draw.row0", bits, 8);
    words("draw.row1", bits + 8, 8);
    SetDCBrushColor(dc, 0x01000003u);
    PatBlt(dc, 0, 0, 1, 1, PATCOPY);
    SetDCBrushColor(dc, 0x01000030u);
    PatBlt(dc, 1, 0, 1, 1, PATCOPY);
    SetDCBrushColor(dc, 0x02112233u);
    PatBlt(dc, 2, 0, 1, 1, PATCOPY);
    SetDCBrushColor(dc, 0x03112233u);
    PatBlt(dc, 3, 0, 1, 1, PATCOPY);
    SetDCBrushColor(dc, 0xFFFFFFFFu);
    PatBlt(dc, 4, 0, 1, 1, PATCOPY);
    SetDCBrushColor(dc, 0x10FF0003u);
    PatBlt(dc, 5, 0, 1, 1, PATCOPY);
    SetDCBrushColor(dc, 0x00445566u);
    area.left = 6;
    area.top = 0;
    area.right = 8;
    area.bottom = 1;
    ANSWER("draw.fillrect", FillRect(dc, &area, (HBRUSH)GetStockObject(DC_BRUSH)));
    for (i = 0; i < 6; i++) {
        SetDCPenColor(dc, odd[i]);
        MoveToEx(dc, i, 1, NULL);
        LineTo(dc, i + 1, 1);
    }
    GdiFlush();
    words("draw.odd0", bits, 8);
    words("draw.odd1", bits + 8, 8);
    kinds(dc, bits, 0x00FF0003u);
    kinds(dc, bits, 0x000000FFu);
    ANSWER("draw.icm", SetICMMode(dc, 2));
    ANSWER("draw.icm.query", SetICMMode(dc, 3));
    SetDCBrushColor(dc, 0x00123456u);
    SetDCPenColor(dc, 0x00FE4080u);
    PatBlt(dc, 0, 0, 3, 1, PATCOPY);
    ANSWER("draw.icm.setpixel", SetPixel(dc, 3, 0, 0x00C08040u));
    ANSWER("draw.icm.getpixel", GetPixel(dc, 0, 0));
    BitBlt(dc, 4, 0, 4, 1, dc, 0, 0, SRCCOPY);
    MoveToEx(dc, 0, 1, NULL);
    LineTo(dc, 8, 1);
    GdiFlush();
    words("draw.icm0", bits, 8);
    words("draw.icm1", bits + 8, 8);
    ANSWER("draw.outside", SetICMMode(dc, 4));
    PatBlt(dc, 0, 0, 3, 1, PATCOPY);
    GdiFlush();
    words("draw.outside0", bits, 8);
    SetICMMode(dc, 1);
    ANSWER("draw.keep", SetLayout(dc, 8));
    PatBlt(dc, 1, 0, 2, 1, BLACKNESS);
    BitBlt(dc, 0, 1, 4, 1, dc, 0, 0, SRCCOPY);
    GdiFlush();
    words("draw.keep0", bits, 8);
    words("draw.keep1", bits + 8, 8);
    SetLayout(dc, 0);
    SelectObject(dc, old);
    DeleteObject(dib);
    DeleteDC(dc);
}

/* 形と深さの違う面の DC で、色の管理の状態を順に替える。 */
static void managed(const char *kind, HDC dc) {
    put(kind);
    put(":\r\n");
    ANSWER(" query", SetICMMode(dc, 3));
    ANSWER(" on", SetICMMode(dc, 2));
    ANSWER(" query.on", SetICMMode(dc, 3));
    ANSWER(" on.again", SetICMMode(dc, 2));
    ANSWER(" off", SetICMMode(dc, 1));
    ANSWER(" on.second", SetICMMode(dc, 2));
    ANSWER(" outside", SetICMMode(dc, 4));
    ANSWER(" on.outside", SetICMMode(dc, 2));
    ANSWER(" query.last", SetICMMode(dc, 3));
    ANSWER(" off.last", SetICMMode(dc, 1));
}

static void surfaces(HDC screen) {
    static BITMAPINFO256 info;
    static const WORD depths[] = {32, 24, 16, 8, 1};
    static const char *const names[] = {"managed.dib32", "managed.dib24", "managed.dib16", "managed.dib8", "managed.dib1"};
    HDC dc = CreateCompatibleDC(NULL);
    HBITMAP bitmap;
    HGDIOBJ old;
    int i;
    managed("managed.default", dc);
    managed("managed.screen", screen);
    for (i = 0; i < 5; i++) {
        LPVOID bits = NULL;
        info.header.size = 40;
        info.header.width = 8;
        info.header.height = -2;
        info.header.planes = 1;
        info.header.bit_count = depths[i];
        info.colors[1].red = 0xFF;
        bitmap = CreateDIBSection(dc, &info, 0, &bits, NULL, 0);
        old = SelectObject(dc, bitmap);
        managed(names[i], dc);
        SelectObject(dc, old);
        DeleteObject(bitmap);
    }
    bitmap = CreateCompatibleBitmap(screen, 4, 3);
    old = SelectObject(dc, bitmap);
    managed("managed.device", dc);
    SelectObject(dc, old);
    DeleteObject(bitmap);
    managed("managed.default.last", dc);
    DeleteDC(dc);
    /* 面を替える順と、DIB セクションでの失敗を挟むかどうか。 */
    {
        HDC other = CreateCompatibleDC(NULL);
        HDC third = CreateCompatibleDC(NULL);
        HBITMAP section;
        HBITMAP device = CreateCompatibleBitmap(screen, 4, 3);
        LPVOID bits;
        info.header.bit_count = 32;
        section = CreateDIBSection(other, &info, 0, &bits, NULL, 0);
        ANSWER("order.other", SetICMMode(other, 2));
        old = SelectObject(other, device);
        ANSWER("order.other.device", SetICMMode(other, 2));
        SetICMMode(other, 1);
        ANSWER("order.other.device.again", SetICMMode(other, 2));
        SelectObject(other, old);
        ANSWER("order.other.default", SetICMMode(other, 2));
        SelectObject(other, section);
        ANSWER("order.other.section.query", SetICMMode(other, 3));
        SelectObject(other, old);
        ANSWER("order.other.unused", SetICMMode(other, 2));
        SelectObject(other, section);
        ANSWER("order.other.section", SetICMMode(other, 2));
        SelectObject(other, old);
        ANSWER("order.other.after", SetICMMode(other, 2));
        SelectObject(third, device);
        ANSWER("order.third.device", SetICMMode(third, 2));
        SelectObject(third, old);
        ANSWER("order.third.default", SetICMMode(third, 2));
        DeleteDC(other);
        DeleteDC(third);
        DeleteObject(section);
        DeleteObject(device);
    }
}

static void layout(const char *kind, HDC dc) {
    static const DWORD values[] = {0, 1, 0, 8, 9, 2, 0x10, 0x80000000u, 0xFFFFFFFFu, 0};
    DWORD i;
    put(kind);
    put(":\r\n");
    ANSWER(" layout.get", GetLayout(dc));
    for (i = 0; i < sizeof values / sizeof values[0]; i++) {
        line(" layout.value", values[i]);
        ANSWER("  set", SetLayout(dc, values[i]));
        ANSWER("  get", GetLayout(dc));
    }
}

static void origin(const char *name, HDC dc) {
    DWORD at[3];
    untouched(at, 3);
    ANSWER(name, GetDCOrgEx(dc, (POINT *)at));
    words(" at", at, 3);
}

static void dimension(const char *name, HGDIOBJ bitmap) {
    DWORD size[3];
    put(name);
    put(":\r\n");
    untouched(size, 3);
    ANSWER(" get", GetBitmapDimensionEx(bitmap, (SIZE *)size));
    words("  size", size, 3);
    untouched(size, 3);
    ANSWER(" set", SetBitmapDimensionEx(bitmap, 123, -45, (SIZE *)size));
    words("  size", size, 3);
    ANSWER(" set.null", SetBitmapDimensionEx(bitmap, 7, 8, NULL));
    untouched(size, 3);
    ANSWER(" get.again", GetBitmapDimensionEx(bitmap, (SIZE *)size));
    words("  size", size, 3);
}

static void device(const char *name, HDC dc) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(dc != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (dc != NULL) {
        ANSWER(" type", GetObjectType(dc));
        ANSWER(" bits", GetDeviceCaps(dc, 12));
        ANSWER(" delete", DeleteDC(dc));
        ANSWER(" type.deleted", GetObjectType(dc));
    }
}

#define DEVICE(name, call) (SetLastError(MARK), device((name), (call)))

void entry(void) {
    static const WORD display[] = {'D', 'I', 'S', 'P', 'L', 'A', 'Y', 0};
    static const WORD lower[] = {'d', 'i', 's', 'p', 'l', 'a', 'y', 0};
    static const WORD longer[] = {'D', 'I', 'S', 'P', 'L', 'A', 'Y', '1', 0};
    static const WORD other[] = {'S', 'A', 'K', 'E', 'D', 'R', 'V', 0};
    WNDCLASSA class_ = {0};
    HDC memory;
    HDC dead;
    HDC screen;
    HDC client;
    HWND hwnd;
    HBITMAP bitmap;
    HGDIOBJ brush;
    DWORD limit;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    memory = CreateCompatibleDC(NULL);
    dead = CreateCompatibleDC(NULL);
    DeleteDC(dead);
    screen = GetDC(NULL);
    brush = CreateSolidBrush(0x00112233u);

    colors("memory", memory, dead);
    colors("screen", screen, dead);
    ANSWER("brush.null", SetDCBrushColor(NULL, 1));
    ANSWER("brush.null.get", GetDCBrushColor(NULL));
    ANSWER("pen.null", SetDCPenColor(NULL, 1));
    ANSWER("pen.null.get", GetDCPenColor(NULL));
    ANSWER("brush.notdc", SetDCBrushColor((HDC)brush, 1));
    ANSWER("pen.notdc", SetDCPenColor((HDC)brush, 1));
    drawn();

    layout("layout.memory", memory);
    layout("layout.screen", screen);
    ANSWER("layout.null", GetLayout(NULL));
    ANSWER("layout.null.set", SetLayout(NULL, 1));
    ANSWER("layout.dead", GetLayout(dead));
    ANSWER("layout.dead.set", SetLayout(dead, 1));

    limit = GdiGetBatchLimit();
    line("batch.first", limit);
    ANSWER("batch.set1", GdiSetBatchLimit(1));
    ANSWER("batch.get1", GdiGetBatchLimit());
    ANSWER("batch.set0", GdiSetBatchLimit(0));
    ANSWER("batch.get0", GdiGetBatchLimit());
    ANSWER("batch.set20", GdiSetBatchLimit(20));
    ANSWER("batch.set21", GdiSetBatchLimit(21));
    ANSWER("batch.get21", GdiGetBatchLimit());
    ANSWER("batch.setbig", GdiSetBatchLimit(0x7FFFFFFFu));
    ANSWER("batch.getbig", GdiGetBatchLimit());
    ANSWER("batch.setminus", GdiSetBatchLimit(0xFFFFFFFFu));
    ANSWER("batch.getminus", GdiGetBatchLimit());
    ANSWER("batch.restore", GdiSetBatchLimit(0));

    ANSWER("icm.query", SetICMMode(memory, 3));
    ANSWER("icm.on", SetICMMode(memory, 2));
    ANSWER("icm.query.on", SetICMMode(memory, 3));
    ANSWER("icm.on.again", SetICMMode(memory, 2));
    ANSWER("icm.off", SetICMMode(memory, 1));
    ANSWER("icm.query.off", SetICMMode(memory, 3));
    ANSWER("icm.outside", SetICMMode(memory, 4));
    ANSWER("icm.query.outside", SetICMMode(memory, 3));
    ANSWER("icm.on.outside", SetICMMode(memory, 2));
    ANSWER("icm.outside.on", SetICMMode(memory, 4));
    ANSWER("icm.off.outside", SetICMMode(memory, 1));
    ANSWER("icm.zero", SetICMMode(memory, 0));
    ANSWER("icm.big", SetICMMode(memory, 5));
    ANSWER("icm.minus", SetICMMode(memory, -1));
    ANSWER("icm.null", SetICMMode(NULL, 3));
    ANSWER("icm.null.off", SetICMMode(NULL, 1));
    ANSWER("icm.dead", SetICMMode(dead, 3));
    ANSWER("icm.dead.off", SetICMMode(dead, 1));


    surfaces(screen);
    class_.proc = proc;
    class_.instance = GetModuleHandleA(NULL);
    class_.class_name = "sake-dcattr";
    RegisterClassA(&class_);
    hwnd = CreateWindowExA(0, "sake-dcattr", "", WS_POPUP, 30, 20, 100, 50, NULL, NULL, class_.instance, NULL);
    client = GetDC(hwnd);
    origin("origin.memory", memory);
    origin("origin.screen", screen);
    origin("origin.client", client);
    SetViewportOrgEx(client, 3, 4, NULL);
    origin("origin.client.viewport", client);
    origin("origin.null", NULL);
    origin("origin.dead", dead);
    ANSWER("brush.window", GetDCBrushColor(client));
    ANSWER("pen.window", GetDCPenColor(client));
    ANSWER("layout.window", GetLayout(client));
    ReleaseDC(hwnd, client);
    DestroyWindow(hwnd);

    bitmap = CreateCompatibleBitmap(screen, 4, 3);
    dimension("dimension.device", bitmap);
    dimension("dimension.brush", brush);
    dimension("dimension.stock", GetStockObject(21));
    dimension("dimension.dc", memory);
    dimension("dimension.null", NULL);
    DeleteObject(bitmap);

    DEVICE("dcw.display", CreateDCW(display, NULL, NULL, NULL));
    DEVICE("dcw.lower", CreateDCW(lower, NULL, NULL, NULL));
    DEVICE("dcw.other", CreateDCW(other, NULL, NULL, NULL));
    DEVICE("dcw.null", CreateDCW(NULL, NULL, NULL, NULL));
    DEVICE("dcw.device", CreateDCW(NULL, display, NULL, NULL));
    DEVICE("dcw.both", CreateDCW(display, display, NULL, NULL));
    DEVICE("icw.display", CreateICW(display, NULL, NULL, NULL));
    DEVICE("icw.other", CreateICW(other, NULL, NULL, NULL));
    DEVICE("icw.null", CreateICW(NULL, NULL, NULL, NULL));
    DEVICE("ica.display", CreateICA("DISPLAY", NULL, NULL, NULL));
    DEVICE("ica.lower", CreateICA("display", NULL, NULL, NULL));
    DEVICE("ica.other", CreateICA("SAKEDRV", NULL, NULL, NULL));
    DEVICE("ica.null", CreateICA(NULL, NULL, NULL, NULL));
    DEVICE("ica.device", CreateICA(NULL, "DISPLAY", NULL, NULL));
    DEVICE("ica.both", CreateICA("DISPLAY", "SAKEDEV", NULL, NULL));
    DEVICE("icw.device", CreateICW(NULL, display, NULL, NULL));
    DEVICE("icw.both", CreateICW(display, other, NULL, NULL));
    DEVICE("icw.long", CreateICW(longer, NULL, NULL, NULL));
    DeleteObject(brush);
    ReleaseDC(NULL, screen);
    DeleteDC(memory);
    ExitProcess(42);
}
