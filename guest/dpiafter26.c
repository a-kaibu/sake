/*
 * DPI 96 の SM_CXSIZE を繰り返したときのの呼び出しの後に、最後のエラーがどう変わるかを書く。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI SystemParametersInfoW(UINT action, UINT param, void *out, UINT flags);

#define MARK 1234u

void entry(void) {
    static unsigned metrics[126];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpiafter26: start\r\n");
    metrics[0] = 0;
    GetSystemMetricsForDpi(0, 144);
    SetLastError(MARK);
    line("metric", (DWORD)GetSystemMetricsForDpi(30, 96) > 0);
    line("error", GetLastError());
    SetLastError(MARK);
    line("metric", (DWORD)GetSystemMetricsForDpi(30, 96) > 0);
    line("error", GetLastError());
    SetLastError(MARK);
    line("metric", (DWORD)GetSystemMetrics(30) > 0);
    line("error", GetLastError());
    SetLastError(MARK);
    line("size", (DWORD)(GetSystemMetrics(0x1E) > 0));
    line("error", GetLastError());
    ExitProcess(42);
}
