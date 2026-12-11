/*
 * GDI の Arc の走査を端点の方向ごとに縦断測定する。
 * 固定の楕円に始点の ray を真東に固定して終点を 24 方向に掃引し、逆も測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI Arc(HDC dc, int l, int t, int r, int b, int xs, int ys, int xe, int ye);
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

static const int dirs[24][2] = {
    {1000, 0}, {966, -259}, {866, -500}, {707, -707}, {500, -866}, {259, -966}, {0, -1000}, {-259, -966}, {-500, -866}, {-707, -707}, {-866, -500}, {-966, -259}, {-1000, 0}, {-966, 259}, {-866, 500}, {-707, 707}, {-500, 866}, {-259, 966}, {0, 1000}, {259, 966}, {500, 866}, {707, 707}, {866, 500}, {966, 259}
};

static void dump_arc(DWORD *dp, int w, int h, const char *tag, int idx) {
    int x;
    int y;
    put(tag);
    put_hex((DWORD)idx);
    put(" ");
    put_hex((DWORD)w);
    put(" ");
    put_hex((DWORD)h);
    put("\r\n");
    for (y = 0; y < 10 + h + 2; y++) {
        put("  ");
        for (x = 0; x < 10 + w + 6; x++) {
            put(dp[(47 - y) * 48 + x] != 0 ? "x" : ".");
        }
        put("\r\n");
    }
}

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    DWORD *dp;
    int i;
    int n;
    int k;
    HGDIOBJ nullbrush;
    HGDIOBJ whitepen;
    static const int sizes[7][2] = {{16,16},{15,15},{16,12},{12,16},{8,8},{7,7},{6,5}};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiarcsweep: start\r\n");
    dstbmp = dib32(48, 48, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    nullbrush = GetStockObject(5);
    whitepen = CreatePen(0, 1, 0xffffff);
    SelectObject(dstdc, whitepen);
    SelectObject(dstdc, nullbrush);
    for (n = 0; n < 7; n++) {
        int w = sizes[n][0];
        int h = sizes[n][1];
        int cx = 10 + w / 2;
        int cy = 10 + h / 2;
        for (i = 0; i < 24; i++) {
            for (k = 0; k < 48 * 48; k++) {
                dp[k] = 0;
            }
            Arc(dstdc, 10, 10, 10 + w, 10 + h, 10 + w + 4, cy, cx + dirs[i][0], cy + dirs[i][1]);
            dump_arc(dp, w, h, "ae", i);
            for (k = 0; k < 48 * 48; k++) {
                dp[k] = 0;
            }
            Arc(dstdc, 10, 10, 10 + w, 10 + h, cx + dirs[i][0], cy + dirs[i][1], 10 + w + 4, cy);
            dump_arc(dp, w, h, "as", i);
        }
    }
    put("gdiarcsweep: end\r\n");
    ExitProcess(42);
}
