/*
 * 写像の形の縦断シナリオ (gdi32 の SetMapMode・GetMapMode)。古い体験版 (9e38) は画面の DC に SetMapMode(DC, MM_TEXT) を呼ぶ。
 *
 * 画面の DC (GetDC(NULL)) と互換のメモリの DC で、GetMapMode、SetMapMode(MM_TEXT) の答え (前の形)、もう一度の
 * SetMapMode(MM_TEXT)、範囲の外の形 0 と 9 の SetMapMode、後の GetMapMode を、それぞれの最後のエラー (前に 1234 にする)
 * と書く。無い DC (NULL) の SetMapMode・GetMapMode も書く。
 */
#include "out.h"

typedef void *HDC;
typedef void *HWND;

IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT int WINAPI SetMapMode(HDC dc, int mode);
IMPORT int WINAPI GetMapMode(HDC dc);

#define MARK 1234u
#define MM_TEXT 1

static void show(const char *prefix, const char *name, DWORD value) {
    put(prefix);
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void modes(const char *prefix, HDC dc) {
    SetLastError(MARK);
    show(prefix, ".get", (DWORD)GetMapMode(dc));
    SetLastError(MARK);
    show(prefix, ".text", (DWORD)SetMapMode(dc, MM_TEXT));
    SetLastError(MARK);
    show(prefix, ".text.again", (DWORD)SetMapMode(dc, MM_TEXT));
    SetLastError(MARK);
    show(prefix, ".zero", (DWORD)SetMapMode(dc, 0));
    SetLastError(MARK);
    show(prefix, ".nine", (DWORD)SetMapMode(dc, 9));
    SetLastError(MARK);
    show(prefix, ".get.after", (DWORD)GetMapMode(dc));
}

void entry(void) {
    HDC screen;
    HDC memory;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mapmode: start\r\n");
    screen = GetDC(NULL);
    modes("screen", screen);
    memory = CreateCompatibleDC(screen);
    modes("memory", memory);
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    SetLastError(MARK);
    show("null", ".text", (DWORD)SetMapMode(NULL, MM_TEXT));
    SetLastError(MARK);
    show("null", ".get", (DWORD)GetMapMode(NULL));
    put("mapmode: end\r\n");
    ExitProcess(42);
}
