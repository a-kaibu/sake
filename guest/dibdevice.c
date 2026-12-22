/*
 * 32 ビットの DIB へ、24 ビットと 8 ビットの画素を写す SetDIBitsToDevice の縦断シナリオと、大きさ 0 の CreateDIBSection。
 * 体験版 a3fd は 800x600 の下から上の 24 ビット (BI_RGB) の画素を、メモリ DC の 32 ビットの DIB へ SetDIBitsToDevice で
 * 写し、幅と高さが 0 の CreateDIBSection も呼ぶ。
 *
 * 写す先は 7x6 の下から上の DIB で、写す前に全ての画素を 0x99999999 にする。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "gdi.h"

IMPORT int WINAPI SetDIBitsToDevice(HDC dc, int x, int y, DWORD cx, DWORD cy, int sx, int sy, UINT start, UINT lines,
                                    const void *bits, const void *info, UINT usage);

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

static void copy(const char *name, int x, int y, DWORD cx, DWORD cy, int sx, int sy, UINT start, UINT lines) {
    int result;
    int row;
    int column;
    for (row = 0; row < WIDE * HIGH; row++) {
        pixels[row] = 0x99999999u;
    }
    SetLastError(MARK);
    result = SetDIBitsToDevice(dc, x, y, cx, cy, sx, sy, start, lines, source, &info, DIB_RGB_COLORS);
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

static void section(const char *name, LONG width, LONG height, WORD bits) {
    LPVOID bits_out = (LPVOID)0x5555;
    HBITMAP bitmap;
    header(&target_info, width, height, bits, 0);
    SetLastError(MARK);
    bitmap = CreateDIBSection(dc, &target_info, DIB_RGB_COLORS, &bits_out, NULL, 0);
    put(name);
    put("=");
    put_hex(bitmap != NULL);
    put(" error=");
    put_hex(GetLastError());
    put(" bits=");
    put(bits_out == NULL ? "null" : bits_out == (LPVOID)0x5555 ? "kept" : "set");
    put("\r\n");
}

void entry(void) {
    HBITMAP bitmap;
    LPVOID bits = NULL;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    header(&target_info, WIDE, HIGH, 32, 0);
    bitmap = CreateDIBSection(NULL, &target_info, DIB_RGB_COLORS, &bits, NULL, 0);
    line("setup", bitmap != NULL && bits != NULL);
    pixels = (DWORD *)bits;
    SelectObject(dc, bitmap);
    for (i = 0; i < (int)sizeof source; i++) {
        source[i] = (BYTE)(i + 1);
    }
    for (i = 0; i < 256; i++) {
        info.colors[i].blue = (BYTE)i;
        info.colors[i].green = (BYTE)(i + 0x40);
        info.colors[i].red = (BYTE)(i + 0x80);
        info.colors[i].reserved = 0x77;
    }
    /* 5x4 の 24 ビット: 一行は 15 バイトと詰め物の 1 バイト。 */
    header(&info, 5, 4, 24, 0);
    copy("rgb24.all", 0, 0, 5, 4, 0, 0, 0, 4);
    copy("rgb24.moved", 1, 1, 5, 4, 0, 0, 0, 4);
    copy("rgb24.part", 1, 1, 3, 2, 1, 1, 0, 4);
    copy("rgb24.band", 0, 0, 5, 4, 0, 0, 1, 2);
    copy("rgb24.clipped", 4, 4, 5, 4, 0, 0, 0, 4);
    copy("rgb24.negative", -2, -1, 5, 4, 0, 0, 0, 4);
    header(&info, 5, -4, 24, 0);
    copy("rgb24.topdown", 0, 0, 5, 4, 0, 0, 0, 4);
    header(&info, 5, 4, 8, 0);
    copy("index8.all", 0, 0, 5, 4, 0, 0, 0, 4);
    copy("index8.part", 1, 1, 3, 2, 1, 1, 0, 4);
    header(&info, 5, 4, 8, 256);
    copy("index8.used256", 0, 0, 5, 4, 0, 0, 0, 4);
    header(&info, 5, 4, 8, 10);
    copy("index8.used10", 0, 0, 5, 4, 0, 0, 0, 4);
    section("section.zero", 0, 0, 24);
    section("section.zero32", 0, 0, 32);
    section("section.zero_width", 0, 8, 32);
    section("section.zero_height", 8, 0, 32);
    section("section.negative_width", -8, 8, 32);
    SetLastError(MARK);
    line("select.null", (DWORD)SelectObject(dc, NULL));
    line("select.null.error", GetLastError());
    line("select.kept", SelectObject(dc, bitmap) == bitmap);
    put("dibdevice: exit\r\n");
    ExitProcess(42);
}
