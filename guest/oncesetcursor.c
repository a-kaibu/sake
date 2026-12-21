/*
 * プロセスで最初の GetSystemMetrics の準備 (AdjustWindowRectEx などが共にし、最後のエラーを 0 にする) を、SetCursor が
 * 済ませないかの縦断シナリオ (user32)。体験版 2199 は LoadCursorA・LoadIconA・RegisterClassExA・GetDesktopWindow・
 * GetWindowRect・SetCursor の後で最初に AdjustWindowRectEx を呼ぶ。
 *
 * 最後のエラーを 1234 にして SetCursor (LoadCursorA の矢印) を呼び、後の最後のエラーを書く。次に最後のエラーを 1234 にして
 * AdjustWindowRectEx (準備がまだなら最後のエラーが 0 になる) を呼び、後の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT HCURSOR WINAPI SetCursor(HCURSOR cursor);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u
#define IDC_ARROW ((LPCSTR)32512)

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    HCURSOR arrow;
    RECT rect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncesetcursor: start\r\n");
    arrow = LoadCursorA(NULL, IDC_ARROW);
    put_value("arrow", arrow != NULL);
    put("\r\n");
    SetLastError(MARK);
    SetCursor(arrow);
    put_value("setcursor.error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    SetCursor(arrow);
    put_value("setcursor.again.error", GetLastError());
    put("\r\n");
    rect.left = 0;
    rect.top = 0;
    rect.right = 640;
    rect.bottom = 480;
    SetLastError(MARK);
    put_value("adjustex", (DWORD)AdjustWindowRectEx(&rect, WS_NSCRIPTER, FALSE, 0x100u));
    put_value(" error", GetLastError());
    put("\r\n");
    put("oncesetcursor: end\r\n");
    ExitProcess(42);
}
