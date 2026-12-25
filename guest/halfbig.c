/* 大きな元の HALFTONE の伸び方を画素で見るゲスト (一時的な測定)。 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI StretchBlt(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, DWORD rop);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);

static BITMAPINFO256 info;
static DWORD state;

static DWORD next(void) {
    state = state * 1103515245u + 12345u;
    return (state >> 16) ^ (state << 13);
}

static HBITMAP dib(LONG width, LONG height, BYTE **bits) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    return CreateDIBSection(NULL, &info, 0, (void **)bits, NULL, 0);
}

static const int cases[][4] = {
    { 16, 16, 24, 24 }, { 32, 24, 48, 32 }, { 48, 48, 72, 64 }, { 49, 48, 74, 64 },
    { 64, 48, 96, 64 }, { 64, 48, 128, 96 }, { 64, 4, 96, 6 }, { 4, 64, 6, 96 }, { 64, 48, 65, 49 },
};

void entry(void) {
    HDC dst = CreateCompatibleDC(NULL), src;
    BYTE *dbits = NULL, *sbits = NULL;
    DWORD *dp, *sp;
    int i, c, x, y;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    src = CreateCompatibleDC(NULL);
    SelectObject(dst, dib(128, 128, &dbits));
    SelectObject(src, dib(64, 64, &sbits));
    if (dbits == NULL || sbits == NULL) {
        ExitProcess(1);
    }
    dp = (DWORD *)dbits;
    sp = (DWORD *)sbits;
    state = 0x1234u;
    for (i = 0; i < 64 * 64; i++) {
        sp[i] = next();
    }
    SetStretchBltMode(dst, 4);
    for (c = 0; c < (int)(sizeof cases / sizeof cases[0]); c++) {
        for (i = 0; i < 128 * 128; i++) {
            dp[i] = 0x44332211u;
        }
        StretchBlt(dst, 0, 0, cases[c][2], cases[c][3], src, 0, 0, cases[c][0], cases[c][1], SRCCOPY);
        for (y = 0; y < 3; y++) {
            put_hex((DWORD)c);
            for (x = 0; x < 9; x++) {
                put(" ");
                put_hex(dp[y * 128 + x]);
            }
            put("\r\n");
        }
    }
    ExitProcess(42);
}
