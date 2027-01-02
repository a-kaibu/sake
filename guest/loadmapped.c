/*
 * 資源のビットマップを旗つきで読む (user32 の LoadImageW の IMAGE_BITMAP と LR_LOADTRANSPARENT・LR_LOADMAP3DCOLORS)。
 *
 * 資源は 16×16 で、列 x の色の表の番号が x。左上と左下の画素だけは番号を変える (どちらが先頭の画素かを分ける)。各組について、
 * 読めたか、最後のエラー (前に 1234)、GetObject の幅・高さ・ビット数、上の行と下の行の画素 (GetBitmapBits の 32 ビット) を書く。
 */
#include "gdi.h"
#include "out.h"

IMPORT HANDLE WINAPI LoadImageW(HANDLE instance, const unsigned short *name, UINT type, int cx, int cy, UINT flags);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT LONG WINAPI GetBitmapBits(HBITMAP bitmap, LONG size, LPVOID bits);
IMPORT DWORD WINAPI GetSysColor(int index);

#define MARK 1234u

static DWORD pixels[256];

static void show(HANDLE self, UINT id, int cx, int cy, UINT flags) {
    HBITMAP bitmap;
    DWORD error;
    BITMAP info;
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
    GetObjectA(bitmap, sizeof info, &info);
    put("  width=");
    put_hex((DWORD)info.width);
    put(" height=");
    put_hex((DWORD)info.height);
    put(" bits_pixel=");
    put_hex(info.bits_pixel);
    put("\r\n");
    GetBitmapBits(bitmap, (LONG)sizeof pixels, pixels);
    for (row = 0; row < 16; row += 15) {
        put("  row");
        for (x = 0; x < 16; x++) {
            put(" ");
            put_hex(pixels[row * 16 + x]);
        }
        put("\r\n");
    }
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
    for (id = 1; id <= 11; id++) {
        for (i = 0; i < 4; i++) {
            show(self, id, 0, 0, flags[i]);
        }
    }
    show(self, 1, 16, 16, 0x1020);
    show(self, 99, 0, 0, 0);
    show(self, 99, 0, 0, 0x1020);
    put("loadmapped: end\r\n");
    ExitProcess(42);
}
