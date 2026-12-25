/*
 * 24 ビットと 8 ビットのメモリの DIB を 32 ビットの DIB へ写す StretchDIBits と、GetWindowOrgEx の縦断シナリオ。体験版 c02c の Inno Setup の
 * ウィザードは、左の絵 (194x314、下から上の 24 ビット) を COLORONCOLOR の等倍の StretchDIBits で描き、描く所の原点を GetWindowOrgEx で読む。
 *
 * 写す先は 7x6 の下から上の DIB で、写す前に全ての画素を 0x99999999 にする。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "gdi.h"

IMPORT int WINAPI StretchDIBits(HDC dc, int x, int y, int cx, int cy, int sx, int sy, int scx, int scy, const void *bits, const void *info,
                                UINT usage, DWORD rop);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);
IMPORT BOOL WINAPI GetWindowOrgEx(HDC dc, POINT *point);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int saved);

#define MARK 1234u
#define WIDE 7
#define HIGH 6

static BITMAPINFO256 info;
static BITMAPINFO256 target_info;
static BYTE source[256];
static DWORD *pixels;
static HDC dc;

static void header(BITMAPINFO256 *to, LONG width, LONG height, WORD bits, DWORD used) {
    to->header.size = sizeof(BITMAPINFOHEADER);
    to->header.width = width;
    to->header.height = height;
    to->header.planes = 1;
    to->header.bit_count = bits;
    to->header.compression = BI_RGB;
    to->header.size_image = 0;
    to->header.x_per_meter = 0;
    to->header.y_per_meter = 0;
    to->header.clr_used = used;
    to->header.clr_important = 0;
}

static void copy(const char *name, int x, int y, int cx, int cy, int sx, int sy, int scx, int scy) {
    int result;
    int row;
    int column;
    for (row = 0; row < WIDE * HIGH; row++) {
        pixels[row] = 0x99999999u;
    }
    SetLastError(MARK);
    result = StretchDIBits(dc, x, y, cx, cy, sx, sy, scx, scy, source, &info, DIB_RGB_COLORS, 0x00CC0020u);
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    GdiFlush();
    for (row = 0; row < HIGH; row++) {
        for (column = 0; column < WIDE; column++) {
            put_hex(pixels[row * WIDE + column]);
            put(column + 1 < WIDE ? " " : "\r\n");
        }
    }
}

static void origin(const char *name, HDC from, BOOL given) {
    POINT at = {0x5555, 0x5555};
    BOOL answer;
    DWORD error;
    SetLastError(MARK);
    answer = GetWindowOrgEx(from, given ? &at : NULL);
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(error);
    put(" at=");
    put_hex((DWORD)at.x);
    put(",");
    put_hex((DWORD)at.y);
    put("\r\n");
}

static void modes(const char *const *names) {
    copy(names[0], 0, 0, 5, 4, 0, 0, 5, 4);
    copy(names[1], 1, 1, 3, 2, 1, 1, 3, 2);
    copy(names[2], 0, 0, 7, 6, 0, 0, 5, 4);
    copy(names[3], 1, 1, 3, 2, 0, 0, 5, 4);
}

void entry(void) {
    static const char *const color[4] = {"color.all", "color.part", "color.grow", "color.shrink"};
    static const char *const black[4] = {"black.all", "black.part", "black.grow", "black.shrink"};
    static const char *const topdown[4] = {"topdown.all", "topdown.part", "topdown.grow", "topdown.shrink"};
    static const char *const index8[4] = {"index8.all", "index8.part", "index8.grow", "index8.shrink"};
    HBITMAP bitmap;
    LPVOID bits = NULL;
    POINT old;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wizart: start\r\n");
    dc = CreateCompatibleDC(NULL);
    header(&target_info, WIDE, HIGH, 32, 0);
    bitmap = CreateDIBSection(NULL, &target_info, DIB_RGB_COLORS, &bits, NULL, 0);
    line("setup", bitmap != NULL && bits != NULL);
    pixels = (DWORD *)bits;
    SelectObject(dc, bitmap);
    for (i = 0; i < (int)sizeof source; i++) {
        source[i] = (BYTE)(i * 37 + 1);
    }
    for (i = 0; i < 256; i++) {
        info.colors[i].blue = (BYTE)i;
        info.colors[i].green = (BYTE)(i + 0x40);
        info.colors[i].red = (BYTE)(i + 0x80);
        info.colors[i].reserved = 0x77;
    }
    /* 5x4 の 24 ビット: 一行は 15 バイトと詰め物の 1 バイト。 */
    header(&info, 5, 4, 24, 0);
    modes(black);
    line("mode", (DWORD)SetStretchBltMode(dc, 3));
    modes(color);
    copy("color.clipped", 4, 4, 5, 4, 0, 0, 5, 4);
    copy("color.negative", -2, -1, 5, 4, 0, 0, 5, 4);
    header(&info, 5, -4, 24, 0);
    modes(topdown);
    header(&info, 5, 4, 8, 0);
    modes(index8);
    origin("origin.first", dc, TRUE);
    line("set", (DWORD)SetWindowOrgEx(dc, 5, -7, &old));
    origin("origin.moved", dc, TRUE);
    line("save", (DWORD)SaveDC(dc));
    line("set", (DWORD)SetWindowOrgEx(dc, 11, 13, &old));
    origin("origin.saved", dc, TRUE);
    line("restore", (DWORD)RestoreDC(dc, -1));
    origin("origin.restored", dc, TRUE);
    origin("origin.null", dc, FALSE);
    origin("origin.nodc", NULL, TRUE);
    origin("origin.bitmap", (HDC)bitmap, TRUE);
    DeleteDC(dc);
    origin("origin.deleted", dc, TRUE);
    put("wizart: end\r\n");
    ExitProcess(42);
}
