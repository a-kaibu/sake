/* RoundRect の角のクランプ/スケール規則 — 固定の角に箱の大きさを変える */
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

static void clear(void) {
    int i;
    for (i = 0; i < 50 * 50; i++) { gp[i] = 0; }
}

static void dump(const char *tag, int bw, int bh, int cw, int ch) {
    int x;
    int y;
    put(tag);
    put_hex((DWORD)bw);
    put(" ");
    put_hex((DWORD)bh);
    put(" c");
    put_hex((DWORD)cw);
    put(" ");
    put_hex((DWORD)ch);
    put("\r\n");
    for (y = 0; y < bh; y++) {
        put("  ");
        for (x = 0; x < bw; x++) {
            put(gp[(49 - y) * 50 + x] != 0 ? "x" : ".");
        }
        put("\r\n");
    }
}

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    HGDIOBJ whitepen;
    HGDIOBJ nullbrush;
    int bh;
    int bw;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdirrc: start\r\n");
    dstbmp = dib32(50, 50, &dstbits);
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
    /* 角 6x20 に箱の高さを変える (幅は 20 で余裕) */
    for (bh = 22; bh >= 10; bh -= 2) {
        clear();
        RoundRect(dstdc, 0, 0, 20, bh, 6, 20);
        dump("a", 20, bh, 6, 20);
    }
    /* 角 8x9 に箱の高さを変える */
    for (bh = 30; bh >= 9; bh--) {
        clear();
        RoundRect(dstdc, 0, 0, 20, bh, 8, 9);
        dump("b", 20, bh, 8, 9);
    }
    /* 角 20x6 に箱の幅を変える (横向き) */
    for (bw = 22; bw >= 10; bw -= 2) {
        clear();
        RoundRect(dstdc, 0, 0, bw, 20, 20, 6);
        dump("c", bw, 20, 20, 6);
    }
    put("end\r\n");
    ExitProcess(42);
}
