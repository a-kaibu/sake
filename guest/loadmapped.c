/*
 * 資源のビットマップを旗つきで読む (user32 の LoadImageW の IMAGE_BITMAP と LR_LOADTRANSPARENT・LR_LOADMAP3DCOLORS)。
 *
 * 資源は 16×16 で、列 x の色の表の番号が x。左上と左下の画素だけは番号を変える (どちらが先頭の画素かを分ける)。各組について、
 * 読めたか、最後のエラー (前に 1234)、上の行と下の行の画素 (メモリの DC に選んで GetPixel、右と下の外も) を書く。
 */
#include "gdi.h"
#include "out.h"

IMPORT HANDLE WINAPI LoadImageW(HANDLE instance, const unsigned short *name, UINT type, int cx, int cy, UINT flags);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT DWORD WINAPI GetSysColor(int index);

#define MARK 1234u

IMPORT HANDLE WINAPI LoadImageA(HANDLE instance, const char *name, UINT type, int cx, int cy, UINT flags);

IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);

static DWORD words[16 * 16];

/* 上の行と下の行の 32 ビットの値 (上の 8 ビットも)。 */
static void bytes(HDC dc, HBITMAP bitmap) {
    BITMAPINFOHEADER head = {sizeof(BITMAPINFOHEADER), 16, -16, 1, 32, 0, 0, 0, 0, 0, 0};
    int x, row;
    GetDIBits(dc, bitmap, 0, 16, words, &head, 0);
    for (row = 0; row < 16; row += 15) {
        put("  word");
        for (x = 0; x < 16; x++) {
            put(" ");
            put_hex(words[row * 16 + x]);
        }
        put("\r\n");
    }
}

static void show(HANDLE self, UINT id, int cx, int cy, UINT flags) {
    HBITMAP bitmap;
    DWORD error;
    HDC dc;
    HGDIOBJ old;
    int x, row;
    SetLastError(MARK);
    bitmap = (HBITMAP)LoadImageW(self, (const unsigned short *)(UINT_PTR)id, 0, cx, cy, flags);
    error = GetLastError();
    put("id=");
    put_hex(id);
    put(" size=");
    put_hex((DWORD)cx);
    put(" flags=");
    put_hex(flags);
    put(bitmap == NULL ? " null" : " loaded");
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (bitmap == NULL) {
        return;
    }
    dc = CreateCompatibleDC(NULL);
    old = SelectObject(dc, bitmap);
    for (row = 0; row < 16; row += 15) {
        put("  row");
        for (x = 0; x <= 16; x++) {
            put(" ");
            put_hex(GetPixel(dc, x, row));
        }
        put("\r\n");
    }
    line("  below", GetPixel(dc, 0, 16));
    SelectObject(dc, old);
    if (id == 12) {
        bytes(dc, bitmap);
    }
    DeleteDC(dc);
    DeleteObject(bitmap);
}

static const UINT flags[] = {0, 0x20, 0x1000, 0x1020};
static const int colors[] = {5, 15, 16, 18, 20, 22};

void entry(void) {
    HANDLE self;
    UINT id, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadmapped: start\r\n");
    self = GetModuleHandleA(NULL);
    for (i = 0; i < sizeof(colors) / sizeof(colors[0]); i++) {
        put("color ");
        put_hex((DWORD)colors[i]);
        put("=");
        put_hex(GetSysColor(colors[i]));
        put("\r\n");
    }
    for (id = 1; id <= 13; id++) {
        for (i = 0; i < 4; i++) {
            show(self, id, 0, 0, flags[i]);
        }
    }
    show(self, 1, 16, 16, 0x1020);
    show(self, 99, 0, 0, 0);
    show(self, 99, 0, 0, 0x1020);
    put("ansi ");
    put_hex((DWORD)(LoadImageA(self, (const char *)1, 0, 0, 0, 0x1020) != NULL));
    put("\r\n");
    put("loadmapped: end\r\n");
    ExitProcess(42);
}
