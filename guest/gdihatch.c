/*
 * GDI の網かけのブラシ (CreateHatchBrush) の縦断シナリオ:
 * 網かけの形ごとに PatBlt で塗って画素を読み、模様の並び・前景と背景の色・不透明と透明の
 * 背景・ブラシの原点・正しくない形の応答を書く。
 *
 * 出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "out.h"
#include "gdi.h"

IMPORT HBRUSH WINAPI CreateHatchBrush(int style, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);

static BITMAPINFO256 info;

static HBITMAP dib(LONG width, LONG height, BYTE **out) {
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

/* 画素の色を簡潔に書く: 前景 (赤) は F、背景 (青) は B、他は ?。 */
static void dump(BYTE *bits, LONG width, LONG height) {
    LONG y;
    LONG x;
    DWORD *pixels = (DWORD *)bits;
    /* DIB は下から上。上の行から書く。 */
    for (y = height - 1; y >= 0; y--) {
        for (x = 0; x < width; x++) {
            DWORD v = pixels[y * width + x] & 0xFFFFFFu;
            if (v == 0x000000FFu) {
                put("F");
            } else if (v == 0x00FF0000u) {
                put("B");
            } else {
                put("?");
            }
        }
        put("\r\n");
    }
}

/* 形 `style` のブラシで 16x16 を PATCOPY で塗って書く。 */
static void hatch(HDC dc, BYTE *bits, int style, int mode) {
    HBRUSH brush = CreateHatchBrush(style, 0x000000FFu); /* 赤 (COLORREF は 0x00bbggrr) */
    HGDIOBJ old;
    LONG y;
    DWORD *pixels = (DWORD *)bits;
    if (brush == NULL) {
        put("hatch ");
        put_hex((DWORD)style);
        put(" null\r\n");
        return;
    }
    for (y = 0; y < 16 * 16; y++) {
        pixels[y] = 0;
    }
    old = SelectObject(dc, brush);
    SetBkColor(dc, 0x00FF0000u); /* 青 */
    SetBkMode(dc, mode);
    PatBlt(dc, 0, 0, 16, 16, 0x00F00021u); /* PATCOPY */
    SelectObject(dc, old);
    DeleteObject(brush);
    put("hatch ");
    put_hex((DWORD)style);
    put(" mode ");
    put_hex((DWORD)mode);
    put("\r\n");
    dump(bits, 16, 16);
}

void entry(void) {
    HDC dc;
    HBITMAP bitmap;
    BYTE *bits = NULL;
    HBRUSH brush;
    BYTE logbrush[16];
    int got;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdihatch: start\r\n");
    bitmap = dib(16, 16, &bits);
    line("dib", bitmap != NULL && bits != NULL);
    dc = CreateCompatibleDC(NULL);
    line("dc", dc != NULL);
    if (bitmap == NULL || dc == NULL || bits == NULL) {
        ExitProcess(42);
    }
    SelectObject(dc, bitmap);
    /* 形 0..5 を不透明と透明で。 */
    for (i = 0; i <= 5; i++) {
        hatch(dc, bits, i, 2); /* OPAQUE */
    }
    hatch(dc, bits, 0, 1); /* TRANSPARENT */
    hatch(dc, bits, 3, 1);
    /* 正しくない形。 */
    brush = CreateHatchBrush(6, 0);
    line("style6", brush == NULL);
    brush = CreateHatchBrush(-1, 0);
    line("stylem1", brush == NULL);
    /* GetObjectA の LOGBRUSH。 */
    brush = CreateHatchBrush(3, 0x000000FFu);
    for (i = 0; i < 16; i++) {
        logbrush[i] = (BYTE)0xCC;
    }
    got = GetObjectA(brush, 12, logbrush);
    put("logbrush ");
    put_hex((DWORD)got);
    put(" ");
    for (i = 0; i < 12; i++) {
        put_hex((DWORD)(BYTE)logbrush[i]);
        put(" ");
    }
    put("\r\n");
    DeleteObject(brush);
    /* ブラシの原点を (1, 1) へ動かした形 0。 */
    SetBrushOrgEx(dc, 1, 1, NULL);
    hatch(dc, bits, 0, 2);
    put("gdihatch: end\r\n");
    ExitProcess(42);
}
