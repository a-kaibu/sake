/*
 * GetDIBits の行の末尾の余白と最後のバイトの使わないビット (gdi32) の縦断シナリオ。余白もその外も 0x5A で埋めた DIB セクションを、0xEE で
 * 埋めたバッファへ読む。
 *
 * 行は from.to: DIB セクションのビット数と、読む形式のビット数。GetDIBits の答え、最後のエラー、2 行ぶんのバッファと、その次の 4 バイト。
 */
#include "out.h"
#include "gdi.h"
#include "paint.h"

IMPORT int WINAPI GetDIBits(HDC dc, HGDIOBJ bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);

#define WIDTH 5
#define HEIGHT 2

static BITMAPINFO256 info;
static BYTE target[64];

static DWORD stride(WORD bits) {
    return (WIDTH * bits + 31) / 32 * 4;
}

static void header(WORD bits) {
    unsigned i;
    for (i = 0; i < sizeof info; i++) {
        ((BYTE *)&info)[i] = 0;
    }
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = WIDTH;
    info.header.height = HEIGHT;
    info.header.planes = 1;
    info.header.bit_count = bits;
    for (i = 0; bits <= 8 && i < 1u << bits; i++) {
        info.colors[i].red = (BYTE)(i * 255 / ((1u << bits) - 1));
        info.colors[i].green = info.colors[i].red;
        info.colors[i].blue = info.colors[i].red;
    }
}

static void put_number(DWORD value) {
    char text[3];
    text[0] = (char)('0' + value / 10);
    text[1] = (char)('0' + value % 10);
    text[2] = 0;
    put(text);
}

static void read(HDC dc, HBITMAP bitmap, WORD from, WORD to) {
    unsigned i;
    int lines;
    header(to);
    for (i = 0; i < sizeof target; i++) {
        target[i] = 0xEE;
    }
    SetLastError(1234u);
    lines = GetDIBits(dc, bitmap, 0, HEIGHT, target, &info, DIB_RGB_COLORS);
    put_number(from);
    put(".");
    put_number(to);
    put(" ");
    put_hex((DWORD)lines);
    put(" ");
    put_hex(GetLastError());
    for (i = 0; i < stride(to) * HEIGHT / 4 + 1; i++) {
        put(" ");
        put_hex(((const DWORD *)target)[i]);
    }
    put("\r\n");
}

void entry(void) {
    static const WORD depths[] = {32, 24, 16, 8, 4, 1};
    HDC dc;
    BYTE *bits;
    HBITMAP bitmap;
    unsigned from;
    unsigned to;
    unsigned i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dibpad: start\r\n");
    dc = CreateCompatibleDC(NULL);
    for (from = 0; from < 6; from++) {
        header(depths[from]);
        bits = NULL;
        bitmap = CreateDIBSection(NULL, &info, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
        for (i = 0; i < stride(depths[from]) * HEIGHT; i++) {
            bits[i] = 0x5A;
        }
        for (to = 0; to < 6; to++) {
            if (depths[to] != 8 || depths[from] <= 8) {
                read(dc, bitmap, depths[from], depths[to]);
            }
        }
        DeleteObject(bitmap);
    }
    DeleteDC(dc);
    put("dibpad: exit\r\n");
    ExitProcess(42);
}
