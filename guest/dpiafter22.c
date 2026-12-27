/*
 * DPI 96 の AdjustWindowRectExForDpi の後の SPI_GETNONCLIENTMETRICSの呼び出しの後に、最後のエラーがどう変わるかを書く。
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
    put("dpiafter22: start\r\n");
    metrics[0] = 0;
    GetSystemMetricsForDpi(0, 144);
    {
        RECT rect = {100, 100, 300, 200};
        SetLastError(MARK);
        line("rect", (DWORD)AdjustWindowRectExForDpi(&rect, 0x00CF0000u, 1, 0, 96));
        line("error", GetLastError());
    }
    metrics[0] = 504;
    SetLastError(MARK);
    line("parameters", (DWORD)SystemParametersInfoW(0x29, 504, &metrics[0], 0));
    line("error", GetLastError());
    SetLastError(MARK);
    line("size", (DWORD)(GetSystemMetrics(0x1E) > 0));
    line("error", GetLastError());
    ExitProcess(42);
}
