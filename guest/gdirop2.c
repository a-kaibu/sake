/* ROP2 の真理値表を実機で測る — 矩形の内部 (ブラシ) と枠 (ペン) で
   それぞれ ROP2 の式にペン色とブラシ色のどちらが入るかを決定的に。
   32bpp DIB・dst は固定値、pen #b547dd・brush #e3810b で rop2 を 1-16 掃引。 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT HGDIOBJ WINAPI CreateSolidBrush(DWORD color);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI Polygon(HDC dc, const void *points, int count);
IMPORT int WINAPI SetROP2(HDC dc, int mode);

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

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    DWORD *dp;
    int mode;
    int x;
    int y;
    HGDIOBJ pen;
    HGDIOBJ brush;
    DWORD dst = 0x00a55a3c;
    DWORD penrgb = 0x00b547dd;
    DWORD brushrgb = 0x00e3810b;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdirop2: start\r\n");
    dstbmp = dib32(40, 40, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    pen = CreatePen(0, 1, 0x00dd47b5);
    brush = CreateSolidBrush(0x000b81e3);
    SelectObject(dstdc, pen);
    SelectObject(dstdc, brush);
    for (mode = 1; mode <= 16; mode++) {
        int i;
        for (i = 0; i < 40 * 40; i++) { dp[i] = 0x00a55a3c; }
        SetROP2(dstdc, mode);
        Rectangle(dstdc, 4, 4, 20, 20);
        put("rop");
        put_hex((DWORD)mode);
        put("\r\n");
        /* 枠の画素 (4,4) と内部の画素 (10,10) と外 (2,2) — bottom-up なので行は 40-1-y */
        put("  frame ");
        put_hex(dp[(40 - 1 - 4) * 40 + 4]);
        put(" inner ");
        put_hex(dp[(40 - 1 - 10) * 40 + 10]);
        put(" outer ");
        put_hex(dp[(40 - 1 - 2) * 40 + 2]);
        put("\r\n");
    }
    {
        int modes[3];
        int mi;
        modes[0] = 7;
        modes[1] = 12;
        modes[2] = 13;
        for (mi = 0; mi < 3; mi++) {
            int i;
            for (i = 0; i < 40 * 40; i++) { dp[i] = 0x00a55a3c; }
            SetROP2(dstdc, modes[mi]);
            Ellipse(dstdc, 4, 4, 16, 12);
            put("ell");
            put_hex((DWORD)modes[mi]);
            put("\r\n");
            for (y = 2; y < 14; y++) {
                put("  ");
                for (x = 2; x < 18; x++) {
                    put_hex(dp[(40 - 1 - y) * 40 + x]);
                    put(" ");
                }
                put("\r\n");
            }
        }
    }
    {
        int sizes[3][2];
        int si;
        sizes[0][0] = 10; sizes[0][1] = 2;
        sizes[1][0] = 10; sizes[1][1] = 4;
        sizes[2][0] = 10; sizes[2][1] = 6;
        for (si = 0; si < 3; si++) {
            int i;
            for (i = 0; i < 40 * 40; i++) { dp[i] = 0x00a55a3c; }
            SetROP2(dstdc, 7);
            Ellipse(dstdc, 4, 4, 4 + sizes[si][0], 4 + sizes[si][1]);
            put("flat");
            put_hex((DWORD)sizes[si][0]);
            put(" ");
            put_hex((DWORD)sizes[si][1]);
            put("\r\n");
            for (y = 2; y < 12; y++) {
                put("  ");
                for (x = 2; x < 18; x++) {
                    put_hex(dp[(40 - 1 - y) * 40 + x]);
                    put(" ");
                }
                put("\r\n");
            }
        }
    }
    {
        int i;
        for (i = 0; i < 40 * 40; i++) { dp[i] = dst; }
        SetROP2(dstdc, 7);
        Rectangle(dstdc, 4, 4, 12, 10);
        put("rectxor\r\n");
        for (y = 2; y < 12; y++) {
            put("  ");
            for (x = 2; x < 16; x++) {
                DWORD v = dp[(40 - 1 - y) * 40 + x] & 0xffffff;
                if (v == (penrgb ^ dst)) {
                    put("F");
                } else if (v == (brushrgb ^ dst)) {
                    put("B");
                } else if (v == (penrgb ^ brushrgb ^ dst)) {
                    put("X");
                } else if (v == dst) {
                    put(".");
                } else {
                    put("?");
                }
            }
            put("\r\n");
        }
    }
    {
        int i;
        HGDIOBJ nullpen = GetStockObject(8);
        for (i = 0; i < 40 * 40; i++) { dp[i] = dst; }
        SelectObject(dstdc, nullpen);
        Rectangle(dstdc, 4, 4, 12, 10);
        put("rectnull\r\n");
        for (y = 2; y < 12; y++) {
            put("  ");
            for (x = 2; x < 16; x++) {
                DWORD v = dp[(40 - 1 - y) * 40 + x] & 0xffffff;
                if (v == brushrgb) {
                    put("B");
                } else if (v == dst) {
                    put(".");
                } else {
                    put("?");
                }
            }
            put("\r\n");
        }
        SelectObject(dstdc, pen);
    }
    {
        int i;
        int pts[3][2];
        pts[0][0] = 8; pts[0][1] = 4;
        pts[1][0] = 3; pts[1][1] = 12;
        pts[2][0] = 13; pts[2][1] = 12;
        for (i = 0; i < 40 * 40; i++) { dp[i] = dst; }
        SetROP2(dstdc, 7);
        Polygon(dstdc, pts, 3);
        put("polyxor\r\n");
        for (y = 2; y < 15; y++) {
            put("  ");
            for (x = 1; x < 16; x++) {
                DWORD v = dp[(40 - 1 - y) * 40 + x] & 0xffffff;
                if (v == (penrgb ^ dst)) {
                    put("F");
                } else if (v == (brushrgb ^ dst)) {
                    put("B");
                } else if (v == (penrgb ^ brushrgb ^ dst)) {
                    put("X");
                } else if (v == dst) {
                    put(".");
                } else {
                    put("?");
                }
            }
            put("\r\n");
        }
    }
    SetROP2(dstdc, 13);
    put("gdirop2: end\r\n");
    ExitProcess(42);
}
