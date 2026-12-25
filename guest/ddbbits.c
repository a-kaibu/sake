/*
 * 画面と同じ形式の装置のビットマップと DIB の間の画素の転送 (gdi32 の CreateDIBitmap と GetDIBits) の縦断シナリオ。体験版 b502b06fe9f1
 * (QLIE、Delphi) は、24 ビットの DIB から CreateDIBitmap で装置のビットマップを作り、装置のビットマップを GetDIBits で 32 ビットの
 * DIB へ読む。
 *
 * - make.*: 下から上・上から下の 32・24・16・8・4・1 ビットと 5-6-5 のマスクの DIB の CreateDIBitmap の答え、最後のエラー、
 *   GetObjectA の大きさとビット数、GetBitmapBits の画素。
 * - read.*: CreateCompatibleBitmap に置いた画素の、各形式への GetDIBits の答え、最後のエラー、見出しの書き戻し、画素 (行の末尾の余白と渡した行の
 *   外は 0xEE のまま)。始めの行・行の数・上から下も。
 */
#include "out.h"
#include "gdi.h"
#include "paint.h"

IMPORT HBITMAP WINAPI CreateDIBitmap(HDC dc, const void *header, DWORD init, const void *bits, const void *info, UINT usage);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT int WINAPI GetDIBits(HDC dc, HGDIOBJ bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT LONG WINAPI GetBitmapBits(HBITMAP bitmap, LONG count, void *bits);

#define MARK 1234u
#define WIDTH 5
#define HEIGHT 3

static BITMAPINFO256 info;
static BYTE source[256];
static BYTE target[256];

static void clear(void) {
    unsigned i;
    for (i = 0; i < sizeof info; i++) {
        ((BYTE *)&info)[i] = 0;
    }
    for (i = 0; i < sizeof target; i++) {
        target[i] = 0xEE;
    }
}

static void header(WORD bits, DWORD compression, LONG height) {
    clear();
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = WIDTH;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = bits;
    info.header.compression = compression;
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put("  ");
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void words(const char *name, const void *bytes, unsigned count) {
    const DWORD *at = bytes;
    unsigned i;
    put("  ");
    put(name);
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(at[i]);
    }
    put("\r\n");
}

static void make(const char *name, HDC screen, WORD bits, DWORD compression, LONG height) {
    HBITMAP bitmap;
    BITMAP object;
    unsigned i;
    put(name);
    put("\r\n");
    header(bits, compression, height);
    if (compression == 3) {
        ((DWORD *)info.colors)[0] = 0xF800;
        ((DWORD *)info.colors)[1] = 0x07E0;
        ((DWORD *)info.colors)[2] = 0x001F;
    } else if (bits <= 8) {
        for (i = 0; i < 1u << bits; i++) {
            info.colors[i].red = (BYTE)(i * 7 + 3);
            info.colors[i].green = (BYTE)(i * 13 + 5);
            info.colors[i].blue = (BYTE)(i * 29 + 11);
        }
    }
    SetLastError(MARK);
    bitmap = CreateDIBitmap(screen, &info.header, 4, source, &info, DIB_RGB_COLORS);
    result("made", bitmap != NULL);
    if (bitmap == NULL) {
        return;
    }
    object.width = 0;
    result("object", (DWORD)GetObjectA(bitmap, sizeof object, &object));
    words("bitmap", &object, 5);
    result("bits", (DWORD)GetBitmapBits(bitmap, sizeof target, target));
    words("pixels", target, WIDTH * HEIGHT + 1);
    result("deleted", (DWORD)DeleteObject(bitmap));
}

static void read(const char *name, HDC dc, HBITMAP bitmap, WORD bits, DWORD compression, LONG height, UINT start, UINT lines) {
    put(name);
    put("\r\n");
    header(bits, compression, height);
    SetLastError(MARK);
    result("read", (DWORD)GetDIBits(dc, bitmap, start, lines, target, &info, DIB_RGB_COLORS));
    words("header", &info, 10);
    words("table", info.colors, 4);
    words("pixels", target, 24);
}

void entry(void) {
    HDC screen;
    HDC memory;
    HBITMAP bitmap;
    HGDIOBJ old;
    unsigned i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddbbits: start\r\n");
    for (i = 0; i < sizeof source; i++) {
        source[i] = (BYTE)(i * 37 + 17);
    }
    screen = GetDC(NULL);
    make("make.32", screen, 32, 0, HEIGHT);
    make("make.32.down", screen, 32, 0, -HEIGHT);
    make("make.24", screen, 24, 0, HEIGHT);
    make("make.24.down", screen, 24, 0, -HEIGHT);
    make("make.16", screen, 16, 0, HEIGHT);
    make("make.565", screen, 16, 3, HEIGHT);
    make("make.8", screen, 8, 0, HEIGHT);
    make("make.4", screen, 4, 0, HEIGHT);
    make("make.1", screen, 1, 0, HEIGHT);
    make("make.1.down", screen, 1, 0, -HEIGHT);

    memory = CreateCompatibleDC(screen);
    bitmap = CreateCompatibleBitmap(screen, WIDTH, HEIGHT);
    old = SelectObject(memory, bitmap);
    for (i = 0; i < WIDTH * HEIGHT; i++) {
        SetPixel(memory, (int)(i % WIDTH), (int)(i / WIDTH), RGB(i * 17 + 1, i * 11 + 100, 255 - i * 15));
    }
    SelectObject(memory, old);
    read("read.32", screen, bitmap, 32, 0, HEIGHT, 0, HEIGHT);
    read("read.32.down", screen, bitmap, 32, 0, -HEIGHT, 0, HEIGHT);
    read("read.32.part", screen, bitmap, 32, 0, HEIGHT, 1, 1);
    read("read.32.over", screen, bitmap, 32, 0, HEIGHT, 1, 9);
    read("read.24", screen, bitmap, 24, 0, HEIGHT, 0, HEIGHT);
    read("read.24.down", screen, bitmap, 24, 0, -HEIGHT, 0, HEIGHT);
    read("read.16", screen, bitmap, 16, 0, HEIGHT, 0, HEIGHT);
    read("read.16.fields", screen, bitmap, 16, 3, HEIGHT, 0, HEIGHT);
    read("read.memory", memory, bitmap, 32, 0, HEIGHT, 0, HEIGHT);
    DeleteObject(bitmap);
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    put("ddbbits: exit\r\n");
    ExitProcess(42);
}
