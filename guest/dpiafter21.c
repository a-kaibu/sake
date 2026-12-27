/*
 * DPI 96 の SPI_GETNONCLIENTMETRICS の SystemParametersInfoForDpi を最初の呼び出しにしたとき の後の SPI_GETNONCLIENTMETRICS と最初の SM_CXSIZE の最後のエラーを書く。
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
    put("dpiafter21: start\r\n");
    metrics[0] = 504;
    SetLastError(MARK);
    line("for.dpi", (DWORD)SystemParametersInfoForDpi(0x29, 504, &metrics[0], 0, 96));
    line("error", GetLastError());
    SetLastError(MARK);
    line("for.dpi", (DWORD)SystemParametersInfoForDpi(0x29, 504, &metrics[0], 0, 144));
    line("error", GetLastError());
    metrics[0] = 504;
    SetLastError(MARK);
    line("parameters", (DWORD)SystemParametersInfoW(0x29, 504, &metrics[0], 0));
    line("error", GetLastError());
    SetLastError(MARK);
    line("size", (DWORD)(GetSystemMetrics(0x1E) > 0));
    line("error", GetLastError());
    ExitProcess(42);
}
