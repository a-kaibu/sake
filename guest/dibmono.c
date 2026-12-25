/*
 * DIB を白黒のビットマップへ写す色の規則の縦断シナリオ (gdi32 の CreateDIBitmap の CBM_INIT)。
 *
 * - 32 ビットの DIB: 色の格子の各色が白か黒か。灰色は 256 段の全て。
 * - 1 ビットの DIB: 色表の二つの色の組ごとに、番号 0 と 1 の画素が白か黒か。
 */
#include "answer.h"
#include "paint.h"

IMPORT HBITMAP WINAPI CreateDIBitmap(HDC dc, const BITMAPINFOHEADER *header, DWORD init, const void *bits, const void *info, UINT usage);

#define WIDE 256
static HDC canvas;
static HDC other;
static DWORD *pixels;

static struct {
    BITMAPINFOHEADER header;
    DWORD rest[2 + WIDE];
} dib;

/* 色表の項目の数 (画素は色表の後ろにある)。 */
static DWORD table;

/* 作ったビットマップの一行目の画素を 0 か 1 で書く。 */
static void show(DWORD count) {
    static char text[WIDE + 3];
    HBITMAP bitmap = CreateDIBitmap(NULL, &dib.header, 4, dib.rest + table, &dib, 0);
    HGDIOBJ old = SelectObject(other, bitmap);
    DWORD i;
    BitBlt(canvas, 0, 0, (int)count, 1, other, 0, 0, SRCCOPY);
    GdiFlush();
    for (i = 0; i < count; i++) {
        text[i] = pixels[i] == 0x00FFFFFFu ? '1' : pixels[i] == 0 ? '0' : '?';
    }
    text[count] = '\r';
    text[count + 1] = '\n';
    text[count + 2] = 0;
    put(text);
    SelectObject(other, old);
    DeleteObject(bitmap);
}

static void prepare(int width, WORD bits) {
    dib.header.size = 40;
    dib.header.width = width;
    dib.header.height = 1;
    dib.header.planes = 1;
    dib.header.bit_count = bits;
}

void entry(void) {
    static BITMAPINFO256 info;
    static const DWORD colors[] = {
        0x00000000u, 0x00FFFFFFu, 0x00FF0000u, 0x0000FF00u, 0x000000FFu, 0x00FFFF00u, 0x00FF00FFu, 0x0000FFFFu,
        0x007F7F7Fu, 0x00808080u, 0x00404040u, 0x00C0C0C0u, 0x00010000u, 0x00000001u, 0x00FEFFFFu, 0xFF000000u,
    };
    DWORD red;
    DWORD green;
    DWORD blue;
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    canvas = CreateCompatibleDC(NULL);
    other = CreateCompatibleDC(NULL);
    info.header.size = 40;
    info.header.width = WIDE;
    info.header.height = 1;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(canvas, CreateDIBSection(NULL, &info, 0, (LPVOID *)&pixels, NULL, 0));
    prepare(WIDE, 32);
    for (i = 0; i < WIDE; i++) {
        dib.rest[i] = i * 0x010101u;
    }
    put("gray:\r\n");
    show(WIDE);
    put("grid:\r\n");
    for (red = 0; red < 256; red += 17) {
        for (green = 0; green < 256; green += 17) {
            for (blue = 0; blue < 256; blue += 17) {
                dib.rest[green / 17 * 16 + blue / 17] = red << 16 | green << 8 | blue;
            }
        }
        show(WIDE);
    }
    prepare(2, 1);
    table = 2;
    dib.rest[2] = 0x40;
    for (i = 0; i < 16; i++) {
        for (j = 0; j < 16; j++) {
            dib.rest[0] = colors[i];
            dib.rest[1] = colors[j];
            put_hex(colors[i]);
            put(" ");
            put_hex(colors[j]);
            put(" ");
            show(2);
        }
    }
    /* 4 ビットと 8 ビットの色表の、続く四つの色。 */
    table = 4;
    for (i = 0; i < 16; i++) {
        for (j = 0; j < 4; j++) {
            dib.rest[j] = colors[(i * 3 + j) % 16];
            put_hex(dib.rest[j]);
            put(" ");
        }
        prepare(4, 8);
        dib.header.clr_used = 4;
        dib.rest[4] = 0x03020100u;
        show(4);
        put("nibbles ");
        prepare(4, 4);
        dib.header.clr_used = 4;
        dib.rest[4] = 0x00002301u;
        show(4);
    }
    /* 24 ビットと 16 ビットの白とその隣。 */
    table = 0;
    prepare(4, 24);
    dib.header.clr_used = 0;
    dib.rest[0] = 0xFFFFFFFFu;
    dib.rest[1] = 0xFEFFFEFFu;
    dib.rest[2] = 0x808080FFu;
    put("dib24 ");
    show(4);
    prepare(4, 16);
    dib.rest[0] = 0x7FFE7FFFu;
    dib.rest[1] = 0xFFFF7BDEu;
    put("dib16 ");
    show(4);
    ExitProcess(42);
}
