/*
 * DPI を指定する寸法の関数 を先に呼んでから、プロセスで最初の GetSystemMetrics (SM_CXSCREEN) と最初の SM_CXSIZE が最後のエラーを 0 にするか。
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
    static unsigned font[23];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpiafter2: start\r\n");
    RECT rect = {0, 0, 10, 10};
    GetSystemMetricsForDpi(0, 144);
    GetSystemMetricsForDpi(30, 144);
    AdjustWindowRectExForDpi(&rect, 0x00CF0000u, 0, 0, 144);
    line("spi", (DWORD)SystemParametersInfoForDpi(0x1F, 92, &font[0], 0, 144));
    first();
    ExitProcess(42);
}
