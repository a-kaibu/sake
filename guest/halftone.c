/*
 * 中間調のパレットの縦断シナリオ (gdi32 の CreateHalftonePalette)。古い体験版 (b502) は画面の DC で
 * CreateHalftonePalette を呼ぶ。
 *
 * 画面の DC (GetDC(NULL)) で作ったパレットが NULL でないか、GetObjectA の項目の数、GetPaletteEntries の全ての項目
 * (赤・緑・青・旗)、DeleteObject の答えを、最後のエラー (前に 1234 にする) と書く。NULL の DC で作ったパレットの項目の数も書く。
 */
#include "out.h"

typedef void *HDC;
typedef void *HWND;
typedef unsigned int UINT;
typedef void *HPALETTE;

typedef struct {
    unsigned char red;
    unsigned char green;
    unsigned char blue;
    unsigned char flags;
} PALETTEENTRY;

IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT HPALETTE WINAPI CreateHalftonePalette(HDC dc);
IMPORT int WINAPI GetObjectA(void *object, int size, void *buffer);
IMPORT UINT WINAPI GetPaletteEntries(HPALETTE palette, UINT start, UINT count, PALETTEENTRY *entries);
IMPORT BOOL WINAPI DeleteObject(void *object);

#define MARK 1234u

static PALETTEENTRY entries[300];

static void value(const char *name, DWORD v) {
    put(name);
    put("=");
    put_hex(v);
}

static void dump(const char *name, HDC dc) {
    HPALETTE palette;
    unsigned short count = 0;
    UINT got;
    UINT i;
    SetLastError(MARK);
    palette = CreateHalftonePalette(dc);
    put(name);
    value(" made", palette != NULL);
    value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    value("object", (DWORD)GetObjectA(palette, sizeof(count), &count));
    value(" count", count);
    value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    got = GetPaletteEntries(palette, 0, 300, entries);
    value("entries", got);
    value(" error", GetLastError());
    put("\r\n");
    for (i = 0; i < got && i < 300; i++) {
        value("entry", i);
        value(" rgbf", (DWORD)entries[i].red << 24 | (DWORD)entries[i].green << 16 | (DWORD)entries[i].blue << 8 | entries[i].flags);
        put("\r\n");
    }
    SetLastError(MARK);
    value("delete", (DWORD)DeleteObject(palette));
    value(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("halftone: start\r\n");
    screen = GetDC(NULL);
    dump("screen", screen);
    ReleaseDC(NULL, screen);
    dump("null", NULL);
    put("halftone: end\r\n");
    ExitProcess(42);
}
