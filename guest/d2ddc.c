/*
 * DC の描画先 (CreateDCRenderTarget と BindDC)。記述の答え、結び付ける前後の状態、DC の元の画素に重ねた描画の画素を書く。
 */
#include "d2ddevice.h"
#include "gdi.h"

#define DC_BIND 57
#define ACROSS 16
#define DOWN 8

IMPORT HDC WINAPI GetDC(HWND window);
IMPORT int WINAPI ReleaseDC(HWND window, HDC dc);

static HDC memory;
static DWORD *seen;

static void dib_rows(const char *name) {
    const DWORD *above = NULL;
    DWORD x, y;
    put(name);
    put("\r\n");
    for (y = 0; y < DOWN; y++) {
        const DWORD *row = seen + y * ACROSS;
        DWORD same = above != NULL;
        for (x = 0; same && x < ACROSS; x++) {
            same = row[x] == above[x];
        }
        if (same) {
            put(" =\r\n");
        } else {
            words("", row, ACROSS);
        }
        above = row;
    }
}

/* DC の画素を、場所ごとに違う色と透けで埋め直す。 */
static void refill(void) {
    DWORD i;
    for (i = 0; i < ACROSS * DOWN; i++) {
        seen[i] = (i % 4) * 0x40000000u | 0x00102030u + i * 0x00010101u;
    }
}

static void answers(void) {
    static const DWORD properties[][7] = {
        {0, 0, 0, 0, 0, 0, 0}, {0, BGRA, 0, 0, 0, 0, 0}, {0, BGRA, PREMULTIPLIED, 0, 0, 0, 0}, {0, BGRA, 2, 0, 0, 0, 0},
        {0, BGRA, 3, 0, 0, 0, 0}, {0, 0, PREMULTIPLIED, 0, 0, 0, 0}, {0, 0, 3, 0, 0, 0, 0}, {0, 28, PREMULTIPLIED, 0, 0, 0, 0},
        {1, BGRA, 3, 0, 0, 2, 0}, {0, BGRA, PREMULTIPLIED, DOTS144, DOTS120, 0, 0}, {0, BGRA, PREMULTIPLIED, MINUS, MINUS, 0, 0},
        {3, BGRA, PREMULTIPLIED, 0, 0, 0, 0}, {0, BGRA, PREMULTIPLIED, 0, 0, 4, 0}, {0, BGRA, PREMULTIPLIED, 0, 0, 0, 5},
    };
    DWORD i;
    for (i = 0; i < sizeof properties / sizeof properties[0]; i++) {
        void *made = UNTOUCHED;
        DWORD hr;
        words("properties", properties[i], 7);
        hr = SLOT(CALL2, factory, FACTORY_CREATE_DC_RENDER_TARGET)(factory, (DWORD)properties[i], (DWORD)&made);
        made_line("target", hr, &made);
        if (hr == 0) {
            structure("  format", made, TARGET_GET_PIXEL_FORMAT, 2);
            structure("  pixels", made, TARGET_GET_PIXEL_SIZE, 2);
            release_line("  release", made);
        }
    }
}

static void paint(DWORD alpha) {
    static const DWORD ink[4] = {ONE, HALF, ZERO, HALF};
    static const DWORD wash[4] = {ZERO, ONE, HALF, HALF};
    static const DWORD rect[4] = {ONE, ONE, FOUR, FOUR};
    static const LONG place[4] = {2, 1, 14, 7};
    static const LONG other[4] = {0, 0, 5, 3};
    static const LONG empty[4] = {3, 3, 3, 6};
    static const LONG inverted[4] = {6, 5, 2, 1};
    static const LONG outside[4] = {10, 4, 40, 30};
    DWORD properties[7] = {0, BGRA, 0, 0, 0, 0, 0};
    void *target = NULL, *brush = NULL;
    properties[2] = alpha;
    line("alpha", alpha);
    line("target", SLOT(CALL2, factory, FACTORY_CREATE_DC_RENDER_TARGET)(factory, (DWORD)properties, (DWORD)&target));
    line("brush", SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)ink, 0, (DWORD)&brush));
    begin(target);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    line("unbound", end(target));
    line("bind.dc", SLOT(CALL2, target, DC_BIND)(target, 0, (DWORD)place));
    line("bind.empty", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)empty));
    structure("  pixels", target, TARGET_GET_PIXEL_SIZE, 2);
    line("bind.inverted", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)inverted));
    structure("  pixels", target, TARGET_GET_PIXEL_SIZE, 2);
    line("bind", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)place));
    structure("  size", target, TARGET_GET_SIZE, 2);
    structure("  pixels", target, TARGET_GET_PIXEL_SIZE, 2);
    refill();
    begin(target);
    line("over", end(target));
    dib_rows("nothing");
    begin(target);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    line("over", end(target));
    dib_rows("filled");
    refill();
    begin(target);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    line("again", end(target));
    dib_rows("refilled");
    refill();
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    line("clear", end(target));
    dib_rows("cleared");
    refill();
    line("bind.other", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)other));
    begin(target);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    line("over", end(target));
    dib_rows("moved");
    refill();
    line("bind.outside", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)outside));
    begin(target);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    line("over", end(target));
    dib_rows("clipped");
    release_line("brush.release", brush);
    release_line("release", target);
}

static void dc_fill(void *target, const DWORD *rect, void *brush) {
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
}

/* DC の画素を読み書きする時と、DC の切り抜きと原点と、結び付ける長方形の形を測る。 */
static void mixing(void) {
    static const DWORD ink[4] = {ONE, HALF, ZERO, HALF};
    static const DWORD rect[4] = {ONE, ONE, FOUR, FOUR};
    static const LONG place[4] = {2, 1, 14, 7};
    static const LONG empty[4] = {3, 3, 3, 6};
    static const LONG inverted[4] = {6, 5, 2, 1};
    DWORD properties[7] = {0, BGRA, PREMULTIPLIED, 0, 0, 0, 0};
    DWORD dotted[7] = {0, BGRA, PREMULTIPLIED, DOTS144, DOTS120, 0, 0};
    void *target = NULL, *brush = NULL, *child = NULL;
    line("target", SLOT(CALL2, factory, FACTORY_CREATE_DC_RENDER_TARGET)(factory, (DWORD)properties, (DWORD)&target));
    line("brush", SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)ink, 0, (DWORD)&brush));
    structure("size.unbound", target, TARGET_GET_SIZE, 2);
    line("bind", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)place));

    /* 描き始めた後に GDI が書いた画素が残るか。 */
    refill();
    begin(target);
    seen[2 * ACROSS + 3] = 0x11223344;
    dc_fill(target, rect, brush);
    seen[2 * ACROSS + 4] = 0x55667788;
    seen[6 * ACROSS + 12] = 0x99aabbcc;
    dib_rows("before.flush");
    line("flush", SLOT(CALL2, target, TARGET_FLUSH)(target, 0, 0));
    dib_rows("after.flush");
    seen[2 * ACROSS + 5] = 0x21314151;
    dc_fill(target, rect, brush);
    seen[3 * ACROSS + 3] = 0x61718191;
    line("over", end(target));
    dib_rows("between");

    /* 描いている間の BindDC。 */
    refill();
    begin(target);
    dc_fill(target, rect, brush);
    line("bind.drawing", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)place));
    line("over", end(target));
    dib_rows("rebound");

    /* DC の切り抜きと原点。 */
    refill();
    IntersectClipRect(memory, 4, 3, 16, 8);
    line("bind", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)place));
    begin(target);
    dc_fill(target, rect, brush);
    line("over", end(target));
    dib_rows("clip");
    SelectClipRgn(memory, NULL);
    refill();
    SetViewportOrgEx(memory, 3, 1, NULL);
    line("bind", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)place));
    begin(target);
    dc_fill(target, rect, brush);
    line("over", end(target));
    dib_rows("origin");
    SetViewportOrgEx(memory, 0, 0, NULL);

    refill();
    line("bind.empty", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)empty));
    begin(target);
    dc_fill(target, rect, brush);
    line("over", end(target));
    dib_rows("empty");
    line("bind.inverted", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)inverted));
    structure("  size", target, TARGET_GET_SIZE, 2);
    begin(target);
    dc_fill(target, rect, brush);
    line("over", end(target));
    dib_rows("inverted");
    release_line("brush.release", brush);
    release_line("release", target);

    /* 点の数を指定した描画先と、合わせた描画先。 */
    line("target", SLOT(CALL2, factory, FACTORY_CREATE_DC_RENDER_TARGET)(factory, (DWORD)dotted, (DWORD)&target));
    line("bind", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)place));
    structure("  size", target, TARGET_GET_SIZE, 2);
    structure("  pixels", target, TARGET_GET_PIXEL_SIZE, 2);
    line("brush", SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)ink, 0, (DWORD)&brush));
    refill();
    begin(target);
    dc_fill(target, rect, brush);
    line("over", end(target));
    dib_rows("dotted");
    line("child", SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, 0, 0, 0, 0, (DWORD)&child));
    if (child != NULL) {
        structure("  size", child, TARGET_GET_SIZE, 2);
        structure("  pixels", child, TARGET_GET_PIXEL_SIZE, 2);
        structure("  format", child, TARGET_GET_PIXEL_FORMAT, 2);
        release_line("child.release", child);
    }
    release_line("brush.release", brush);
    release_line("release", target);
}

static void pixels_of(const char *name, HDC dc) {
    static const int across[6] = {0, 2, 3, 5, 6, 14}, down[6] = {0, 1, 2, 4, 5, 7};
    DWORD row[6];
    int x, y;
    put(name);
    put("\r\n");
    for (y = 0; y < 6; y++) {
        for (x = 0; x < 6; x++) {
            row[x] = GetPixel(dc, across[x], down[y]);
        }
        words("", row, 6);
    }
}

/* 描かずに終える一枚、照会、ウィンドウの DC。 */
static void others(void) {
    static const DWORD ink[4] = {ONE, HALF, ZERO, HALF};
    static const DWORD wash[4] = {ZERO, ONE, HALF, ONE};
    static const DWORD rect[4] = {ONE, ONE, FOUR, FOUR};
    static const LONG place[4] = {2, 1, 14, 7};
    DWORD properties[7] = {0, BGRA, PREMULTIPLIED, 0, 0, 0, 0};
    void *target = NULL, *brush = NULL;
    HDC screen;
    line("target", SLOT(CALL2, factory, FACTORY_CREATE_DC_RENDER_TARGET)(factory, (DWORD)properties, (DWORD)&target));
    all_faces("dc", target);
    begin(target);
    line("unbound.empty", end(target));
    release_line("release", target);
    release_line("factory.release", factory);
    target_start("d2ddc window");
    line("target", SLOT(CALL2, factory, FACTORY_CREATE_DC_RENDER_TARGET)(factory, (DWORD)properties, (DWORD)&target));
    line("brush", SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)ink, 0, (DWORD)&brush));
    screen = GetDC(window);
    line("dc", screen != NULL);
    line("bind", SLOT(CALL2, target, DC_BIND)(target, (DWORD)screen, (DWORD)place));
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    line("over", end(target));
    pixels_of("cleared", screen);
    begin(target);
    dc_fill(target, rect, brush);
    line("over", end(target));
    pixels_of("filled", screen);
    ReleaseDC(window, screen);
    release_line("brush.release", brush);
    release_line("release", target);
}

void entry(void) {
    BITMAPINFO256 info = {0};
    HBITMAP bitmap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d2ddc: start\r\n");
    line("factory", D2D1CreateFactory(0, d2d_faces[1].iid, NULL, &factory));
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = ACROSS;
    info.header.height = -DOWN;
    info.header.planes = 1;
    info.header.bit_count = 32;
    memory = CreateCompatibleDC(NULL);
    bitmap = CreateDIBSection(memory, &info, 0, (LPVOID *)&seen, NULL, 0);
    line("dib", bitmap != NULL);
    SelectObject(memory, bitmap);
    answers();
    paint(PREMULTIPLIED);
    paint(3);
    mixing();
    others();
    DeleteDC(memory);
    DeleteObject(bitmap);
    target_end("d2ddc");
    ExitProcess(42);
}
