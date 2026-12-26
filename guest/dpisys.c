/*
 * user32 の GetDpiForSystem と GetDpiForWindow。manifest の無い実行ファイルで、返す DPI と最後のエラーを出す
 * (デスクトップ・自分の隠れたウィンドウ・壊したウィンドウ・NULL・でたらめな値)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetDpiForSystem(void);
IMPORT DWORD WINAPI GetDpiForWindow(HANDLE window);
IMPORT HANDLE WINAPI GetDesktopWindow(void);
IMPORT HANDLE WINAPI CreateWindowExA(DWORD ex, LPCSTR class_name, LPCSTR name, DWORD style, int x, int y, int cx, int cy, HANDLE parent, HANDLE menu, HANDLE instance, void *param);
IMPORT BOOL WINAPI DestroyWindow(HANDLE window);

#define MARK 1234u

static void system_dpi(void) {
    SetLastError(MARK);
    DWORD dpi = GetDpiForSystem();
    DWORD error = GetLastError();
    line("system", dpi);
    line(" error", error);
}

static void window_dpi(const char *name, HANDLE window) {
    SetLastError(MARK);
    DWORD dpi = GetDpiForWindow(window);
    DWORD error = GetLastError();
    put(name);
    put("\r\n");
    line(" dpi", dpi);
    line(" error", error);
}

void entry(void) {
    HANDLE window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpisys: start\r\n");
    system_dpi();
    window_dpi("null", NULL);
    window_dpi("bogus", (HANDLE)0x12345678);
    window_dpi("desktop", GetDesktopWindow());
    window = CreateWindowExA(0, "STATIC", "dpi", 0x80000000u, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    window_dpi("own", window);
    DestroyWindow(window);
    window_dpi("destroyed", window);
    system_dpi();
    put("dpisys: end\r\n");
    ExitProcess(42);
}
