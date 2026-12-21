/*
 * プロセスで最初の GetSystemMetrics の準備 (最後のエラーを 0 にする) を、wsprintfA・GetDesktopWindow・GetWindowRect が
 * 済ませないかの縦断シナリオ (user32)。古い体験版は wsprintfA で窓の題名を作り、デスクトップの長方形を読んでから
 * SetRect と AdjustWindowRectEx で窓の大きさを決める。
 *
 * 最後のエラーを 1234 にして各関数を呼び、各々の後の最後のエラーを書く。次に GetSystemMetrics(SM_CXSCREEN)
 * (プロセスで最初の呼び出しの準備がまだなら最後のエラーが 0 になる) と AdjustWindowRectEx (最初の SM_CXSIZE の準備が
 * まだなら最後のエラーが 0 になる) の後の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT int __cdecl wsprintfA(char *out, const char *format, ...);

#define WS_CAPTIONED_POPUP 0x82CA0000u
#define MARK 1234u

static void row(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    RECT rect;
    char text[32];
    HWND desktop;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncedesk: start\r\n");
    SetLastError(MARK);
    row("wsprintf", (DWORD)wsprintfA(text, "%s %d", "sake", 7));
    SetLastError(MARK);
    desktop = GetDesktopWindow();
    row("desktop", (DWORD)(desktop != NULL));
    SetLastError(MARK);
    row("window_rect", (DWORD)GetWindowRect(desktop, &rect));
    SetLastError(MARK);
    row("screen", (DWORD)(GetSystemMetrics(0) > 0));
    rect.left = 0;
    rect.top = 0;
    rect.right = 640;
    rect.bottom = 480;
    SetLastError(MARK);
    row("adjust", (DWORD)AdjustWindowRectEx(&rect, WS_CAPTIONED_POPUP, FALSE, 0));
    put("oncedesk: exit\r\n");
    ExitProcess(42);
}
