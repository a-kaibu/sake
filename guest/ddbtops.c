/*
 * 画面と互換のビットマップの、色に使わない上の 8 ビットの縦断シナリオ (gdi32 の描画の関数)。
 *
 * 上の 8 ビットに値のある画素を置いたビットマップへ同じ描画をして、GetBitmapBits で読んだ画素を書く。同じ画素の 32 ビットの
 * DIB セクションへも同じ描画をして、全ての画素が等しいかも書く。
 */
#include "answer.h"
#include "paint.h"

IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);
IMPORT LONG WINAPI GetBitmapBits(HBITMAP bitmap, LONG count, void *bits);
IMPORT LONG WINAPI SetBitmapBits(HBITMAP bitmap, DWORD count, const void *bits);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, COLORREF color);
IMPORT int WINAPI SetROP2(HDC dc, int mode);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);
IMPORT BOOL WINAPI StretchBlt(HDC to, int x, int y, int cx, int cy, HDC from, int sx, int sy, int scx, int scy, DWORD rop);
IMPORT int WINAPI StretchDIBits(HDC dc, int x, int y, int cx, int cy, int sx, int sy, int scx, int scy, const void *bits, const void *info, UINT usage, DWORD rop);

#define WIDE 8
#define HIGH 4
#define COUNT (WIDE * HIGH)

static DWORD start[COUNT];
static DWORD other[COUNT];
static DWORD seen[COUNT];
static DWORD *section;
static BITMAPINFO256 info;
static HBITMAP bitmap;
static HBITMAP source;
static HDC device;
static HDC memory;
static HDC from;
static HDC plain;

typedef void (*DRAW)(HDC dc);

static void fill(HDC dc) { PatBlt(dc, 1, 1, 5, 2, PATCOPY); }
static void invert(HDC dc) { PatBlt(dc, 1, 1, 5, 2, DSTINVERT); }
static void mix(HDC dc) { PatBlt(dc, 1, 1, 5, 2, 0x005A0049u); }
static void white(HDC dc) { PatBlt(dc, 1, 1, 5, 2, WHITENESS); }
static void black(HDC dc) { PatBlt(dc, 1, 1, 5, 2, BLACKNESS); }
static void pixel(HDC dc) { SetPixel(dc, 2, 1, 0x00563412u); }
static void rectangle(HDC dc) { Rectangle(dc, 1, 0, 7, 4); }
static void across(HDC dc) { MoveToEx(dc, 0, 0, NULL); LineTo(dc, 7, 3); }
static void across_xor(HDC dc) { SetROP2(dc, 7); across(dc); SetROP2(dc, 13); }
static void across_not(HDC dc) { SetROP2(dc, 6); across(dc); SetROP2(dc, 13); }
static void copy(HDC dc) { BitBlt(dc, 1, 1, 5, 2, from, 0, 0, SRCCOPY); }
static void both(HDC dc) { BitBlt(dc, 1, 1, 5, 2, from, 0, 0, 0x00660046u); }
static void with(HDC dc) { BitBlt(dc, 1, 1, 5, 2, from, 0, 0, 0x008800C6u); }
static void device_copy(HDC dc) { BitBlt(dc, 1, 1, 5, 2, plain, 0, 0, SRCCOPY); }
static void itself(HDC dc) { BitBlt(dc, 1, 1, 5, 2, dc, 0, 0, SRCCOPY); }
static void grown(HDC dc) { SetStretchBltMode(dc, 3); StretchBlt(dc, 0, 0, 8, 4, from, 0, 0, 3, 2, SRCCOPY); }
static void grown_device(HDC dc) { SetStretchBltMode(dc, 3); StretchBlt(dc, 0, 0, 8, 4, plain, 0, 0, 3, 2, SRCCOPY); }
static void bits(HDC dc) { StretchDIBits(dc, 1, 1, 5, 2, 0, 0, 5, 2, other, &info, 0, SRCCOPY); }
static void bits_offset(HDC dc) { StretchDIBits(dc, 1, 1, 5, 2, 1, 1, 5, 2, other, &info, 0, SRCCOPY); }
static void rect(HDC dc) {
    static const RECT area = {1, 1, 6, 3};
    FillRect(dc, &area, GetStockObject(2));
}

static void draw(const char *name, DRAW with_dc) {
    DWORD i;
    DWORD same = 1;
    SetBitmapBits(bitmap, sizeof start, start);
    for (i = 0; i < COUNT; i++) {
        section[i] = start[i];
    }
    with_dc(device);
    with_dc(memory);
    GdiFlush();
    GetBitmapBits(bitmap, sizeof seen, seen);
    for (i = 0; i < COUNT; i++) {
        if (seen[i] != section[i]) {
            same = 0;
        }
    }
    put(name);
    put(":\r\n");
    line(" same", same);
    for (i = 0; i < HIGH; i++) {
        words(" row", seen + i * WIDE, WIDE);
    }
}

void entry(void) {
    LPVOID made;
    HDC dcs[2];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < COUNT; i++) {
        start[i] = 0x10203040u + i * 0x05010204u;
        other[i] = 0xF0C0A080u - i * 0x07030201u;
    }
    info.header.size = 40;
    info.header.width = WIDE;
    info.header.height = -HIGH;
    info.header.planes = 1;
    info.header.bit_count = 32;
    device = CreateCompatibleDC(NULL);
    memory = CreateCompatibleDC(NULL);
    from = CreateCompatibleDC(NULL);
    plain = CreateCompatibleDC(NULL);
    bitmap = CreateBitmap(WIDE, HIGH, 1, 32, start);
    SelectObject(device, bitmap);
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, &made, NULL, 0));
    section = made;
    SelectObject(from, CreateDIBSection(NULL, &info, 0, &made, NULL, 0));
    for (i = 0; i < COUNT; i++) {
        ((DWORD *)made)[i] = other[i];
    }
    source = CreateBitmap(WIDE, HIGH, 1, 32, other);
    SelectObject(plain, source);
    dcs[0] = device;
    dcs[1] = memory;
    for (i = 0; i < 2; i++) {
        SelectObject(dcs[i], CreateSolidBrush(0x00A05070u));
        SelectObject(dcs[i], CreatePen(0, 1, 0x00302010u));
    }
    draw("patcopy", fill);
    draw("dstinvert", invert);
    draw("patinvert", mix);
    draw("whiteness", white);
    draw("blackness", black);
    draw("setpixel", pixel);
    draw("rectangle", rectangle);
    draw("line", across);
    draw("line.xor", across_xor);
    draw("line.not", across_not);
    draw("srccopy", copy);
    draw("srcinvert", both);
    draw("srcand", with);
    draw("srccopy.device", device_copy);
    draw("srccopy.itself", itself);
    draw("stretch", grown);
    draw("stretch.device", grown_device);
    draw("dibits", bits);
    draw("dibits.offset", bits_offset);
    draw("fillrect", rect);
    ExitProcess(42);
}
