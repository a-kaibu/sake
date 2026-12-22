/*
 * GetMenuCheckMarkDimensions が、プロセスで最初の GetSystemMetrics の準備 (guest/metricfirst.c) を済ませるか。
 * 先に呼んでから AdjustWindowRectEx を呼び、最後のエラーが 0 になれば、準備を済ませていない。
 */
#include "out.h"
#include "user.h"

#define MARK 1234u

IMPORT LONG WINAPI GetMenuCheckMarkDimensions(void);
IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD exstyle);

void entry(void) {
    RECT rect = {0, 0, 640, 480};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    line("size", (DWORD)GetMenuCheckMarkDimensions());
    line("before", GetLastError());
    SetLastError(MARK);
    line("adjustex", (DWORD)AdjustWindowRectEx(&rect, 0x00CA0000u, FALSE, 0x100u));
    line("error", GetLastError());
    ExitProcess(42);
}
