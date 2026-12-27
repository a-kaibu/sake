/*
 * DPI の意識の文脈の関数 を先に呼んでから、プロセスで最初の GetSystemMetrics (SM_CXSCREEN) と最初の SM_CXSIZE が最後のエラーを 0 にするか。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"

IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u

static void first(void) {
    SetLastError(MARK);
    line("screen", (DWORD)(GetSystemMetrics(0) > 0));
    line("error", GetLastError());
    SetLastError(MARK);
    line("size", (DWORD)(GetSystemMetrics(0x1E) > 0));
    line("error", GetLastError());
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpiafter: start\r\n");
    HANDLE context = GetThreadDpiAwarenessContext();
    GetAwarenessFromDpiAwarenessContext(context);
    GetDpiFromDpiAwarenessContext(context);
    AreDpiAwarenessContextsEqual(context, context);
    IsValidDpiAwarenessContext(context);
    SetThreadDpiAwarenessContext((HANDLE)-2);
    SetThreadDpiAwarenessContext(context);
    SetProcessDpiAwarenessContext((HANDLE)-4);
    GetSystemDpiForProcess(NULL);
    GetWindowDpiAwarenessContext(NULL);
    EnableNonClientDpiScaling(NULL);
    first();
    ExitProcess(42);
}
