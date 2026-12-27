/*
 * AdjustWindowRectExForDpi をプロセスで最初の user32 の呼び出しにしたときの最後のエラーと、その後の最初の GetSystemMetrics の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"

IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u

void entry(void) {
    RECT rect = {0, 0, 10, 10};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpiafter3: start\r\n");
    SetLastError(MARK);
    line("adjust", (DWORD)AdjustWindowRectExForDpi(&rect, 0x00CF0000u, 0, 0, 144));
    line("error", GetLastError());
    SetLastError(MARK);
    line("screen", (DWORD)(GetSystemMetrics(0) > 0));
    line("error", GetLastError());
    SetLastError(MARK);
    line("size", (DWORD)(GetSystemMetrics(0x1E) > 0));
    line("error", GetLastError());
    ExitProcess(42);
}
