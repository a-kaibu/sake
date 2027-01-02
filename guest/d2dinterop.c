/*
 * ID2D1GdiInteropRenderTarget の GetDC と ReleaseDC。DC の描画先と窓の描画先で、DC に見える画素と、GDI で描いた後の画素を書く。
 */
#include "d2ddevice.h"
#include "gdi.h"

#define DC_BIND 57
#define INTEROP_GET_DC 3
#define INTEROP_RELEASE_DC 4
#define ACROSS 8
#define DOWN 4

static const DWORD iid_interop[4] = {0xE0DB51C3u, 0x4BAE6F77u, 0x75E4D5B3u, 0x3858B309u};

static HDC memory;
static DWORD *seen;

static void dib_rows(const char *name) {
    DWORD y;
    put(name);
    put("\r\n");
    for (y = 0; y < DOWN; y++) {
        words("", seen + y * ACROSS, ACROSS);
    }
}

static void lent_rows(const char *name, HDC dc) {
    DWORD row[ACROSS];
    int x, y;
    put(name);
    put("\r\n");
    for (y = 0; y < DOWN; y++) {
        for (x = 0; x < ACROSS; x++) {
            row[x] = GetPixel(dc, x, y);
        }
        words("", row, ACROSS);
    }
}

static DWORD lend(void *interop, DWORD mode, HDC *dc) {
    *dc = (HDC)UNTOUCHED;
    return SLOT(CALL2, interop, INTEROP_GET_DC)(interop, mode, (DWORD)dc);
}

static DWORD give(void *interop, const LONG *rect) {
    return SLOT(CALL1, interop, INTEROP_RELEASE_DC)(interop, (DWORD)rect);
}

static void drawn(HDC dc) {
    RECT area = {1, 1, 3, 3};
    HBRUSH brush = CreateSolidBrush(0x0000C080);
    FillRect(dc, &area, brush);
    SetPixel(dc, 5, 2, 0x00402010);
    DeleteObject(brush);
}

static void mode_of(void *target, void *interop, void *brush, DWORD mode) {
    static const DWORD wash[4] = {ZERO, ONE, HALF, HALF};
    static const DWORD rect[4] = {FOUR, ZERO, 0x40C00000u, FOUR};
    HDC dc;
    DWORD i;
    line("mode", mode);
    for (i = 0; i < ACROSS * DOWN; i++) {
        seen[i] = 0xFF102030u + i;
    }
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    line("get", lend(interop, mode, &dc));
    line("get.given", dc != NULL && dc != (HDC)UNTOUCHED);
    lent_rows("lent", dc);
    drawn(dc);
    line("give", give(interop, NULL));
    line("end", end(target));
    dib_rows("after");
}

void entry(void) {
    static const DWORD ink[4] = {ONE, HALF, ZERO, HALF};
    static const LONG place[4] = {0, 0, ACROSS, DOWN};
    static const LONG part[4] = {1, 1, 2, 2};
    static const DWORD alphas[2] = {PREMULTIPLIED, 3};
    BITMAPINFO256 info = {0};
    HBITMAP bitmap;
    void *target = NULL, *brush = NULL, *interop = NULL;
    HDC dc, second;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d2dinterop: start\r\n");
    line("factory", D2D1CreateFactory(0, d2d_faces[1].iid, NULL, &factory));
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = ACROSS;
    info.header.height = -DOWN;
    info.header.planes = 1;
    info.header.bit_count = 32;
    memory = CreateCompatibleDC(NULL);
    bitmap = CreateDIBSection(memory, &info, 0, (LPVOID *)&seen, NULL, 0);
    SelectObject(memory, bitmap);
    for (i = 0; i < 2; i++) {
        DWORD properties[7] = {0, BGRA, 0, 0, 0, 0, 0};
        properties[2] = alphas[i];
        line("alpha", alphas[i]);
        line("target", SLOT(CALL2, factory, FACTORY_CREATE_DC_RENDER_TARGET)(factory, (DWORD)properties, (DWORD)&target));
        line("interop", SLOT(CALL2, target, D3D9_QUERY_INTERFACE)(target, (DWORD)iid_interop, (DWORD)&interop));
        line("brush", SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)ink, 0, (DWORD)&brush));
        line("bind", SLOT(CALL2, target, DC_BIND)(target, (DWORD)memory, (DWORD)place));
        line("outside.get", lend(interop, 0, &dc));
        line("outside.given", dc == (HDC)UNTOUCHED ? 2u : dc != NULL);
        line("outside.give", give(interop, NULL));
        mode_of(target, interop, brush, 0);
        mode_of(target, interop, brush, 1);

        put("twice\r\n");
        begin(target);
        line("first", lend(interop, 0, &dc));
        line("second", lend(interop, 0, &second));
        line("second.given", second == (HDC)UNTOUCHED ? 2u : (second != NULL) + (second == dc ? 2u : 0u));
        line("give", give(interop, NULL));
        line("give.again", give(interop, NULL));
        line("end", end(target));

        put("held\r\n");
        begin(target);
        line("get", lend(interop, 0, &dc));
        SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)place, (DWORD)brush);
        line("end.held", end(target));
        line("give.after", give(interop, NULL));

        put("part\r\n");
        begin(target);
        SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)ink);
        line("get", lend(interop, 0, &dc));
        drawn(dc);
        line("give", give(interop, part));
        line("end", end(target));
        dib_rows("after");

        release_line("interop.release", interop);
        release_line("brush.release", brush);
        release_line("release", target);
    }
    release_line("factory.release", factory);
    DeleteDC(memory);
    DeleteObject(bitmap);
    put("d2dinterop: end\r\n");
    ExitProcess(42);
}
