/* roundrect-15/-0 と同じ形状の検証測定 — 掃引データとの照合用 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI RoundRect(HDC dc, int left, int top, int right, int bottom, int w, int h);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);

static BITMAPINFO256 info;

static HBITMAP dib32(LONG width, LONG height, BYTE **out) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    return CreateDIBSection(NULL, &info, 0, (void **)out, NULL, 0);
}

static DWORD *gp;

static void dump(const char *tag, int l, int t, int w, int h) {
    int x;
    int y;
    put(tag);
    put("\r\n");
    for (y = 0; y < h; y++) {
        put("  ");
        for (x = 0; x < w; x++) {
            put(gp[(19 - (t + y)) * 20 + (l + x)] != 0 ? "x" : ".");
        }
        put("\r\n");
    }
}

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    int i;
    HGDIOBJ whitepen;
    HGDIOBJ nullbrush;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiinv: start\r\n");
    dstbmp = dib32(20, 20, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    gp = (DWORD *)dstbits;
    whitepen = CreatePen(0, 1, 0xffffff);
    nullbrush = GetStockObject(5);
    SelectObject(dstdc, whitepen);
    SelectObject(dstdc, nullbrush);
    /* roundrect-15: (1,1)-(14,17) 角 8x9 */
    for (i = 0; i < 400; i++) { gp[i] = 0; }
    RoundRect(dstdc, 1, 1, 14, 17, 8, 9);
    dump("rr15", 1, 1, 13, 16);
    /* roundrect-0: (1,1)-(8,17) 角 6x20 */
    for (i = 0; i < 400; i++) { gp[i] = 0; }
    RoundRect(dstdc, 1, 1, 8, 17, 6, 20);
    dump("rr0", 1, 1, 7, 16);
    put("end\r\n");
    ExitProcess(42);
}
