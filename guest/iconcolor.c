/*
 * 色のある資源のアイコンの DrawIcon (user32、資源は guest/iconcolor.rc)。
 *
 * 32x32 の 1・4・8 ビットの像を並べ方の違う組 (100 から 105) にし、LoadIconA で読んで、地の色で塗った 36x36 の 32 ビットの面の
 * (2, 2) に DrawIcon で描く。面の行ごとに、色と続く画素の数を書く。右の 8 列は AND の面が 1 で、色が 0 の所と 0 でない所がある。
 */
#include "gdi.h"
#include "out.h"

IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT BOOL WINAPI DrawIcon(HDC dc, int x, int y, HANDLE icon);
IMPORT HANDLE WINAPI LoadIconA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

#define MARK 1234u
#define SIDE 36

static BITMAPINFO256 info;
static DWORD *pixels;
static HDC memory;

static void draw(DWORD group) {
    HANDLE icon;
    DWORD result, error;
    int x, y;
    for (x = 0; x < SIDE * SIDE; x++) {
        pixels[x] = 0x00408080u;
    }
    line("group", group);
    icon = LoadIconA(GetModuleHandleA(0), (LPCSTR)group);
    line("  loaded", icon != 0);
    SetLastError(MARK);
    result = (DWORD)DrawIcon(memory, 2, 2, icon);
    error = GetLastError();
    GdiFlush();
    line("  drawn", result);
    line("  error", error);
    for (y = 0; y < SIDE; y++) {
        int start = 0;
        for (x = 1; x <= SIDE; x++) {
            if (x == SIDE || pixels[y * SIDE + x] != pixels[y * SIDE + start]) {
                put(" ");
                put_hex(pixels[y * SIDE + start]);
                put("*");
                put_hex((DWORD)(x - start));
                start = x;
            }
        }
        put("\r\n");
    }
}

void entry(void) {
    DWORD group;
    HBITMAP bitmap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = SIDE;
    info.header.height = -SIDE;
    info.header.planes = 1;
    info.header.bit_count = 32;
    memory = CreateCompatibleDC(0);
    bitmap = CreateDIBSection(memory, &info, 0, (LPVOID *)&pixels, 0, 0);
    SelectObject(memory, bitmap);
    for (group = 100; group <= 105; group++) {
        draw(group);
    }
    ExitProcess(42);
}
