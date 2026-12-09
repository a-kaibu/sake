/*
 * GDI の RoundRect の縦断シナリオ: 丸い角の矩形の画素の選び方を測る。
 * 角の大きさを変えた複数の形で、辺のまっすぐな部分の規則を切り分ける。
 */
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

static void dump(DWORD *dp, int stride, int x0, int y0, int x1, int y1, int tag) {
    int x;
    int y;
    for (y = y0; y <= y1; y++) {
        put("q");
        put_hex((DWORD)tag);
        put_hex((DWORD)y);
        put(" ");
        for (x = x0; x <= x1; x++) {
            put(dp[(15 - y) * stride + x] != 0 ? "x" : ".");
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
    DWORD ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiround: start\r\n");
    dstbmp = dib32(32, 16, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    SelectObject(dstdc, CreatePen(0, 1, 0x00FFFFFFu));
    SelectObject(dstdc, GetStockObject(5));
    /* 形 A: 箱 (1,1)-(13,11) 角 6x4 — 前回と同じ */
    ret = (DWORD)RoundRect(dstdc, 1, 1, 13, 11, 6, 4);
    line("round", ret);
    dump(dp, 32, 0, 0, 14, 11, 0);
    /* 形 B: 箱 (17,1)-(29,11) 角 4x2 */
    for (i = 0; i < 32 * 16; i++) {
        if ((i % 32) >= 16) {
            dp[i] = 0;
        }
    }
    ret = (DWORD)RoundRect(dstdc, 17, 1, 29, 11, 4, 2);
    line("round.b", ret);
    dump(dp, 32, 16, 0, 30, 11, 1);
    /* 形 C: 同じ箱で角 8x6 — 上半分だけ重ねて測るため別の場所ではない。消してから */
    for (i = 0; i < 32 * 16; i++) {
        if ((i % 32) >= 16) {
            dp[i] = 0;
        }
    }
    ret = (DWORD)RoundRect(dstdc, 17, 1, 29, 11, 8, 6);
    line("round.c", ret);
    dump(dp, 32, 16, 0, 30, 11, 2);
    /* 検査 */
    ret = (DWORD)RoundRect(NULL, 1, 1, 13, 11, 6, 4);
    line("null.dc", ret);
    ret = (DWORD)RoundRect(dstdc, 1, 1, 13, 11, 0, 0);
    line("zero.corner", ret);
    put("gdiround: end\r\n");
    ExitProcess(42);
}
