/* 楕円の塗りと枠の重なりを XOR (R2_XORPEN) で全サイズ測定する。
   XOR は可換なので、画素ごとに 枠だけ/塗りだけ/両方/なし を完全に分類できる:
   何もなし = dst、枠だけ = pen^dst、塗りだけ = brush^dst、両方 = pen^brush^dst。
   COPY では枠に隠れて見えない重なりがこれで直接見える (guest/gdirop2 で確かめた規則)。 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT HGDIOBJ WINAPI CreateSolidBrush(DWORD color);
IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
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
    int w;
    int h;
    int x;
    int y;
    HGDIOBJ pen;
    HGDIOBJ brush;
    DWORD dst = 0x00a55a3c;
    DWORD penrgb = 0x00b547dd;
    DWORD brushrgb = 0x00e3810b;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiellxor: start\r\n");
    dstbmp = dib32(48, 48, &dstbits);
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
    SetROP2(dstdc, 7);
    for (h = 1; h <= 40; h++) {
        for (w = 1; w <= 40; w++) {
            int i;
            for (i = 0; i < 48 * 48; i++) { dp[i] = dst; }
            Ellipse(dstdc, 2, 2, 2 + w, 2 + h);
            put("ex");
            put_hex((DWORD)w);
            put(" ");
            put_hex((DWORD)h);
            put("\r\n");
            for (y = 0; y < h + 4; y++) {
                put("  ");
                for (x = 0; x < w + 4; x++) {
                    DWORD v = dp[(48 - 1 - y) * 48 + x] & 0xffffff;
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
    }
    put("gdiellxor: end\r\n");
    ExitProcess(42);
}
