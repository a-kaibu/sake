/*
 * プロセスで最初の GetSystemMetrics の準備 (最後のエラーを 0 にする) を、SetRect と FindWindowA が済ませないかの縦断
 * シナリオ (user32)。古いゲームは SetRect と FindWindowA の後に、題名の欄のあるポップアップを CreateWindowExA で作る。
 *
 * 最後のエラーを 1234 にして SetRect・FindWindowA を呼び、各々の後の最後のエラーを書く。次に GetSystemMetrics(SM_CXSCREEN)
 * (プロセスで最初の呼び出しの準備がまだなら最後のエラーが 0 になる) と AdjustWindowRect (最初の SM_CXSIZE の準備が
 * まだなら最後のエラーが 0 になる) の後の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
IMPORT BOOL WINAPI SetRect(RECT *rect, int left, int top, int right, int bottom);
IMPORT HWND WINAPI FindWindowA(LPCSTR class_name, LPCSTR name);
IMPORT int WINAPI GetSystemMetrics(int index);

#define WS_CAPTIONED_POPUP 0x82CA0000u
#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    RECT rect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncerect: start\r\n");
    SetLastError(MARK);
    put_value("set_rect", (DWORD)SetRect(&rect, 0, 0, 640, 480));
    put_value("rect.right", (DWORD)rect.right);
    SetLastError(MARK);
    put_value("set_rect.null", (DWORD)SetRect(NULL, 0, 0, 640, 480));
    SetLastError(MARK);
    put_value("find.missing", (DWORD)(FindWindowA("SakeOnceRectMissing", NULL) != NULL));
    SetLastError(MARK);
    put_value("find.missing_title", (DWORD)(FindWindowA(NULL, "SakeOnceRectMissingTitle") != NULL));
    SetLastError(MARK);
    put_value("screen", (DWORD)(GetSystemMetrics(0) > 0));
    SetLastError(MARK);
    put_value("adjust", (DWORD)AdjustWindowRect(&rect, WS_CAPTIONED_POPUP, FALSE));
    put("oncerect: exit\r\n");
    ExitProcess(42);
}
