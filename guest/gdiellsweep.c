/*
 * GDI の Ellipse の走査を代表的な幅と高さで縦断測定する。
 * 枠だけ (NULL_BRUSH)、塗りだけ (NULL_PEN)、ペンとブラシの両方の画素を、
 * 実行ごとに大きくならないように独立な 2 つの 32 ビットのハッシュに畳む。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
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

static void mix(DWORD sums[2], DWORD value) {
    sums[0] ^= value;
    sums[0] *= 16777619u;
    sums[1] += value;
    sums[1] += sums[1] << 10;
    sums[1] ^= sums[1] >> 6;
}

static DWORD hash_value(DWORD bit, int x, int y, int w, int h) {
    return bit + (DWORD)x + (DWORD)y * 64u + (DWORD)w * 4096u + (DWORD)h * 65536u;
}

void entry(void) {
    static const int sizes[] = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13, 16, 17, 24, 32, 40 };
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    DWORD *dp;
    DWORD sums[3][2];
    int i;
    int wi;
    int hi;
    int x;
    int y;
    int type;
    HGDIOBJ nullbrush;
    HGDIOBJ nullpen;
    HGDIOBJ whitepen;
    HGDIOBJ whitebrush;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiellsweep: start\r\n");
    dstbmp = dib32(42, 42, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    nullbrush = GetStockObject(5);   /* NULL_BRUSH */
    nullpen = GetStockObject(8);     /* NULL_PEN */
    whitepen = CreatePen(0, 1, 0xffffff);
    whitebrush = CreateSolidBrush(0xffffff);
    for (type = 0; type < 3; type++) {
        sums[type][0] = 2166136261u;
        sums[type][1] = 2654435769u;
    }
    for (wi = 0; wi < 17; wi++) {
        for (hi = 0; hi < 17; hi++) {
            int w = sizes[wi];
            int h = sizes[hi];
            for (type = 0; type < 3; type++) {
                mix(sums[type], 0x01000000u + (DWORD)type * 65536u + (DWORD)w * 256u + (DWORD)h);
                for (i = 0; i < 42 * 42; i++) {
                    dp[i] = 0;
                }
                if (type == 1) {
                    SelectObject(dstdc, nullpen);
                } else {
                    SelectObject(dstdc, whitepen);
                }
                if (type == 0) {
                    SelectObject(dstdc, nullbrush);
                } else {
                    SelectObject(dstdc, whitebrush);
                }
                Ellipse(dstdc, 1, 1, 1 + w, 1 + h);
                for (y = 1; y <= h; y++) {
                    for (x = 1; x <= w; x++) {
                        mix(sums[type], hash_value(dp[(41 - y) * 42 + x] != 0, x, y, w, h));
                    }
                }
            }
        }
    }
    line("cases", 17u * 17u);
    line("fr.sum.a", sums[0][0]);
    line("fr.sum.b", sums[0][1]);
    line("fi.sum.a", sums[1][0]);
    line("fi.sum.b", sums[1][1]);
    line("bo.sum.a", sums[2][0]);
    line("bo.sum.b", sums[2][1]);
    put("gdiellsweep: end\r\n");
    ExitProcess(42);
}
