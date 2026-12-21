/*
 * デスクトップのウィンドウの DC の縦断シナリオ (user32 の GetDC(GetDesktopWindow())・ReleaseDC と gdi32 の GetDeviceCaps)。
 * 古い体験版 (0e23・f5b8) は画面の色の深さを GetDC(GetDesktopWindow()) の GetDeviceCaps(BITSPIXEL) で調べ、
 * ReleaseDC(GetDesktopWindow(), DC) で返す。
 *
 * GetDC の答えが NULL でないか、GetDeviceCaps の BITSPIXEL・PLANES・TECHNOLOGY、ReleaseDC の答え、返した後にもう一度
 * ReleaseDC した答え、二度目の GetDC を画面の DC として ReleaseDC(NULL, DC) で返した答えを、それぞれの最後のエラー
 * (前に 1234 にする) と書く。
 */
#include "out.h"
#include "user.h"

typedef void *HDC;

IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT int WINAPI GetDeviceCaps(HDC dc, int index);

#define MARK 1234u
#define TECHNOLOGY 2
#define BITSPIXEL 12
#define PLANES 14

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    HWND desktop;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("deskdc: start\r\n");
    desktop = GetDesktopWindow();
    SetLastError(MARK);
    dc = GetDC(desktop);
    put_value("get", dc != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("caps bits", (DWORD)GetDeviceCaps(dc, BITSPIXEL));
    put_value(" planes", (DWORD)GetDeviceCaps(dc, PLANES));
    put_value(" technology", (DWORD)GetDeviceCaps(dc, TECHNOLOGY));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("release", (DWORD)ReleaseDC(desktop, dc));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("release.again", (DWORD)ReleaseDC(desktop, dc));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    dc = GetDC(desktop);
    put_value("get.again", dc != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("release.null", (DWORD)ReleaseDC(NULL, dc));
    put_value(" error", GetLastError());
    put("\r\n");
    put("deskdc: end\r\n");
    ExitProcess(42);
}
