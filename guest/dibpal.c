/*
 * DIB_PAL_COLORS で作る 32 ビットの DIB セクションの縦断シナリオ (gdi32 の CreateDIBSection)。古い体験版 (0e23・f5b8) は
 * 画面の色の深さが 32 ビットなら、BITMAPINFOHEADER (800x-600、32 ビット、BI_RGB、色の数 0) と DIB_PAL_COLORS で
 * CreateDIBSection を呼ぶ。
 *
 * 画面の DC と互換のメモリの DC のそれぞれで、32 ビットと 16 ビットと 24 ビット (色表は無い) を DIB_PAL_COLORS で作った答えが
 * NULL でないか、画素の場所が NULL でないか、GetObjectA の DIBSECTION の大きさと BITMAP の欄・見出しの全ての欄・section と
 * offset、最後のエラー (前に 1234 にする) を書く。見出しの解像度と重要な色の数は 0 でない値にする。範囲の外の使い方 (2) も書く。
 */
#include "out.h"

typedef void *HDC;
typedef void *HWND;
typedef unsigned int UINT;

typedef struct {
    DWORD size;
    long width;
    long height;
    unsigned short planes;
    unsigned short bits;
    DWORD compression;
    DWORD image;
    long xppm;
    long yppm;
    DWORD used;
    DWORD important;
} BITMAPINFOHEADER;

typedef struct {
    long type;
    long width;
    long height;
    long width_bytes;
    unsigned short planes;
    unsigned short bits;
    void *pixels;
} BITMAP;

typedef struct {
    BITMAP bitmap;
    BITMAPINFOHEADER header;
    DWORD fields[3];
    void *section;
    DWORD offset;
} DIBSECTION;

IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT void *WINAPI CreateDIBSection(HDC dc, const void *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT int WINAPI GetObjectA(void *object, int size, void *buffer);
IMPORT BOOL WINAPI DeleteObject(void *object);

#define MARK 1234u

static struct {
    BITMAPINFOHEADER header;
    unsigned short colors[256];
} info;

static void value(const char *name, DWORD v) {
    put(name);
    put("=");
    put_hex(v);
}

static void make(const char *name, HDC dc, unsigned short bits, UINT usage) {
    void *pixels = (void *)1;
    void *dib;
    DIBSECTION got;
    DWORD i;
    for (i = 0; i < sizeof(info) / 4; i++) {
        ((DWORD *)&info)[i] = 0;
    }
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = 800;
    info.header.height = -600;
    info.header.planes = 1;
    info.header.bits = bits;
    info.header.xppm = 0x111;
    info.header.yppm = 0x222;
    info.header.important = 0x33;
    SetLastError(MARK);
    dib = CreateDIBSection(dc, &info, usage, &pixels, NULL, 0);
    put(name);
    value(" made", dib != NULL);
    value(" pixels", pixels == NULL ? 0u : pixels == (void *)1 ? 1u : 2u);
    value(" error", GetLastError());
    put("\r\n");
    if (dib == NULL) {
        return;
    }
    for (i = 0; i < sizeof(got) / 4; i++) {
        ((DWORD *)&got)[i] = 0;
    }
    SetLastError(MARK);
    value("  object", (DWORD)GetObjectA(dib, sizeof(got), &got));
    value(" type", (DWORD)got.bitmap.type);
    value(" width", (DWORD)got.bitmap.width);
    value(" height", (DWORD)got.bitmap.height);
    value(" stride", (DWORD)got.bitmap.width_bytes);
    value(" planes", got.bitmap.planes);
    value(" bits", got.bitmap.bits);
    value(" same", got.bitmap.pixels == pixels);
    value(" error", GetLastError());
    put("\r\n");
    value("  header size", got.header.size);
    value(" width", (DWORD)got.header.width);
    value(" height", (DWORD)got.header.height);
    value(" bits", got.header.bits);
    value(" compression", got.header.compression);
    value(" image", got.header.image);
    value(" used", got.header.used);
    value(" fields", got.fields[0]);
    put(",");
    put_hex(got.fields[1]);
    put(",");
    put_hex(got.fields[2]);
    put("\r\n");
    value("  rest planes", got.header.planes);
    value(" xppm", (DWORD)got.header.xppm);
    value(" yppm", (DWORD)got.header.yppm);
    value(" important", got.header.important);
    value(" section", got.section != NULL);
    value(" offset", got.offset);
    put("\r\n");
    SetLastError(MARK);
    value("  delete", (DWORD)DeleteObject(dib));
    value(" error", GetLastError());
    put("\r\n");
}

static void all(const char *prefix, HDC dc) {
    put(prefix);
    put("\r\n");
    make(" pal32", dc, 32, 1);
    make(" pal24", dc, 24, 1);
    make(" pal16", dc, 16, 1);
    make(" rgb16", dc, 16, 0);
    make(" usage2", dc, 32, 2);
}

void entry(void) {
    HDC screen;
    HDC memory;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dibpal: start\r\n");
    screen = GetDC(NULL);
    all("screen", screen);
    memory = CreateCompatibleDC(screen);
    all("memory", memory);
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    put("dibpal: end\r\n");
    ExitProcess(42);
}
