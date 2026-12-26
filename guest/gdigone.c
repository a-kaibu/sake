/*
 * 消した GDI のオブジェクトの GetObjectA の縦断シナリオ (gdi32)。
 *
 * 種類ごとに、作って消した後の GetObjectA の答えと最後のエラーと、出力先に書いたかを書く。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreatePalette(const void *palette);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, COLORREF color);
IMPORT HGDIOBJ WINAPI ExtCreatePen(DWORD style, DWORD width, const void *brush, DWORD count, const DWORD *styles);
IMPORT HGDIOBJ WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);

typedef struct {
    WORD version, count;
    DWORD entries[2];
} PALETTE;

static void gone(const char *name, HGDIOBJ object, BOOL deleted) {
    DWORD words[32];
    DWORD i;
    int answer;
    for (i = 0; i < 32; i++) {
        words[i] = 0xCCCCCCCCu;
    }
    put(name);
    put(" deleted=");
    put_hex((DWORD)deleted);
    SetLastError(1234);
    answer = GetObjectA(object, 24, words);
    put(" object=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put(" word=");
    put_hex(words[0]);
    SetLastError(1234);
    answer = GetObjectA(object, 0, NULL);
    put(" null=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void drop(const char *name, HGDIOBJ object) {
    gone(name, object, DeleteObject(object));
}

void entry(void) {
    static const DWORD solid[3] = {0, 0x00102030, 0};
    static const PALETTE palette = {0x300, 2, {0x00102030, 0x00405060}};
    BITMAPINFO256 info;
    void *bits;
    BYTE *at = (BYTE *)&info;
    HDC dc;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdigone: start\r\n");
    for (i = 0; i < sizeof info; i++) {
        at[i] = 0;
    }
    info.header.size = sizeof info.header;
    info.header.width = 5;
    info.header.height = 3;
    info.header.planes = 1;
    info.header.bit_count = 24;
    dc = CreateCompatibleDC(NULL);
    drop("section", CreateDIBSection(NULL, &info, DIB_RGB_COLORS, &bits, NULL, 0));
    drop("bitmap", CreateCompatibleBitmap(dc, 5, 3));
    drop("brush", CreateSolidBrush(0x00102030));
    drop("pen", CreatePen(0, 1, 0x00102030));
    drop("extpen", ExtCreatePen(0x10000, 3, solid, 0, NULL));
    drop("palette", CreatePalette(&palette));
    drop("region", CreateRectRgn(0, 0, 5, 3));
    gone("dc", dc, DeleteDC(dc));
    put("gdigone: end\r\n");
    ExitProcess(42);
}
