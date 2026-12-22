/*
 * 描画の形の縦断シナリオ (gdi32 の SetGraphicsMode・GetGraphicsMode)。体験版 4025 は描く先のメモリの DC に
 * SetGraphicsMode(DC, GM_COMPATIBLE) を呼ぶ。
 *
 * 画面の DC (GetDC(NULL)) と互換のメモリの DC で、GetGraphicsMode、SetGraphicsMode(GM_COMPATIBLE) の答え (前の形)、もう一度の
 * SetGraphicsMode(GM_COMPATIBLE)、範囲の外の形 0・3・0xffffffff の SetGraphicsMode、後の GetGraphicsMode を、それぞれの最後の
 * エラー (前に 1234 にする) と書く。無い DC (NULL) の SetGraphicsMode・GetGraphicsMode も書く。
 */
#include "out.h"

typedef void *HDC;
typedef void *HWND;

IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT int WINAPI SetGraphicsMode(HDC dc, int mode);
IMPORT int WINAPI GetGraphicsMode(HDC dc);

#define MARK 1234u
#define GM_COMPATIBLE 1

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
    show(prefix, ".get", (DWORD)GetGraphicsMode(dc));
    SetLastError(MARK);
    show(prefix, ".compatible", (DWORD)SetGraphicsMode(dc, GM_COMPATIBLE));
    SetLastError(MARK);
    show(prefix, ".compatible.again", (DWORD)SetGraphicsMode(dc, GM_COMPATIBLE));
    SetLastError(MARK);
    show(prefix, ".zero", (DWORD)SetGraphicsMode(dc, 0));
    SetLastError(MARK);
    show(prefix, ".three", (DWORD)SetGraphicsMode(dc, 3));
    SetLastError(MARK);
    show(prefix, ".all", (DWORD)SetGraphicsMode(dc, -1));
    SetLastError(MARK);
    show(prefix, ".get.after", (DWORD)GetGraphicsMode(dc));
}

void entry(void) {
    HDC screen;
    HDC memory;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gfxmode: start\r\n");
    screen = GetDC(NULL);
    modes("screen", screen);
    memory = CreateCompatibleDC(screen);
    modes("memory", memory);
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    SetLastError(MARK);
    show("null", ".compatible", (DWORD)SetGraphicsMode(NULL, GM_COMPATIBLE));
    SetLastError(MARK);
    show("null", ".get", (DWORD)GetGraphicsMode(NULL));
    SetLastError(MARK);
    show("null", ".zero", (DWORD)SetGraphicsMode(NULL, 0));
    put("gfxmode: end\r\n");
    ExitProcess(42);
}
