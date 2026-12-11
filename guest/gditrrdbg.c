/* RoundRect の全四隅を一つの窓で測る — 箱 90x90 固定で角 1-40 の掃引 (角の二倍が箱を超えない大きさ)。
   窓は箱全体を覆う 45x45。鏡像の仮定なしに角ごとの形を直接取り出す。 */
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

static void one(HDC dstdc, DWORD *dp, int cw, int ch) {
    int x;
    int y;
    int i;
    int bw;
    int bh;
    bw = 2 * cw + 2;
    bh = 2 * ch + 2;
    if (bw < 24) { bw = 24; }
    if (bh < 24) { bh = 24; }
    for (i = 0; i < 91 * 91; i++) { dp[i] = 0; }
    RoundRect(dstdc, 0, 0, bw, bh, cw, ch);
    put("rr");
    put_hex((DWORD)cw);
    put(" ");
    put_hex((DWORD)ch);
    put("\r\n");
    for (y = 0; y < 90; y++) {
        put("  ");
        for (x = 0; x < 90; x++) {
            put(dp[(90 - y) * 91 + x] != 0 ? "x" : ".");
        }
        put("\r\n");
    }
}

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    DWORD *dp;
    int cw;
    int ch;
    HGDIOBJ whitepen;
    HGDIOBJ nullbrush;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gditrrdbg: start\r\n");
    dstbmp = dib32(91, 91, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    whitepen = CreatePen(0, 1, 0xffffff);
    nullbrush = GetStockObject(5);
    SelectObject(dstdc, whitepen);
    SelectObject(dstdc, nullbrush);
    for (ch = 8; ch <= 8; ch++) {
        for (cw = 14; cw <= 18; cw++) {
            one(dstdc, dp, cw, ch);
        }
    }
    put("gditrrdbg: end\r\n");
    ExitProcess(42);
}
