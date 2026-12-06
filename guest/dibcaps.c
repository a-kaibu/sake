/*
 * ビットマップを選んだメモリ DC の GetDeviceCaps の縦断シナリオ (gdi32)。NScripter は CreateCompatibleDC(NULL) に
 * 下から上の 24 ビットの DIB を選んで GetDeviceCaps(LOGPIXELSX・LOGPIXELSY) を呼ぶ。
 *
 * CreateCompatibleDC(NULL) に次のビットマップを選び、番号 -0x100 から 0x200 までの GetDeviceCaps の値と最後のエラーを
 * 画面の DC (GetDC(NULL)) の値と比べ、違う番号だけを書く (`differs.種類.番号`、0x00-0x7F の外は 0 でない値か 1234 でない
 * 最後のエラーの番号を `odd.種類.番号`):
 * - 下から上の DIB (8・16・24・32 ビット)、上から下の 24 ビットの DIB、画面と互換のビットマップ (CreateCompatibleBitmap)。
 * 続けて、ビットマップを選び直して既定のビットマップに戻した DC (`restored`) も同じに比べる。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"
#include "paint.h"

IMPORT int WINAPI GetDeviceCaps(HDC dc, int index);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);

#define MARK 1234u
#define LOW 0x80

static int screen_caps[LOW];

static void show(const char *what, const char *name, int index, int value, DWORD error) {
    put(what);
    put(name);
    put(".");
    put_hex((DWORD)index);
    put("=");
    put_hex((DWORD)value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void scan(const char *name, HDC dc) {
    int index;
    for (index = -0x100; index <= 0x200; index++) {
        int value;
        DWORD error;
        SetLastError(MARK);
        value = GetDeviceCaps(dc, index);
        error = GetLastError();
        if (index >= 0 && index < LOW) {
            if (value != screen_caps[index] || error != MARK) {
                show("differs.", name, index, value, error);
            }
        } else if (value != 0 || error != MARK) {
            show("odd.", name, index, value, error);
        }
    }
    put(name);
    put(": scanned\r\n");
}

static HBITMAP dib(int bits, int height) {
    BITMAPINFO256 info;
    LPVOID pixels = NULL;
    int i;
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = 16;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = (WORD)bits;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    for (i = 0; i < 256; i++) {
        info.colors[i].blue = (BYTE)i;
        info.colors[i].green = (BYTE)i;
        info.colors[i].red = (BYTE)i;
        info.colors[i].reserved = 0;
    }
    return CreateDIBSection(NULL, &info, DIB_RGB_COLORS, &pixels, NULL, 0);
}

static void selected(const char *name, HBITMAP bitmap) {
    HDC dc = CreateCompatibleDC(NULL);
    HGDIOBJ old = SelectObject(dc, bitmap);
    line("selected.ok", old != NULL);
    scan(name, dc);
    SelectObject(dc, old);
    DeleteDC(dc);
    DeleteObject(bitmap);
}

void entry(void) {
    HDC screen;
    HDC dc;
    HGDIOBJ old;
    HBITMAP bitmap;
    int index;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    for (index = 0; index < LOW; index++) {
        screen_caps[index] = GetDeviceCaps(screen, index);
    }
    selected("dib8", dib(8, 12));
    selected("dib16", dib(16, 12));
    selected("dib24", dib(24, 12));
    selected("dib32", dib(32, 12));
    selected("dib24.topdown", dib(24, -12));
    selected("compatible", CreateCompatibleBitmap(screen, 16, 12));
    dc = CreateCompatibleDC(NULL);
    bitmap = dib(24, 12);
    old = SelectObject(dc, bitmap);
    SelectObject(dc, old);
    scan("restored", dc);
    DeleteDC(dc);
    DeleteObject(bitmap);
    ReleaseDC(NULL, screen);
    put("dibcaps: exit\r\n");
    ExitProcess(42);
}
