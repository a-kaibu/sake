/*
 * 全ての様式の AdjustWindowRectExForDpi の後の SPI_GETNONCLIENTMETRICS と最初の SM_CXSIZE の最後のエラーを書く。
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
    put("dpiafter15: start\r\n");
    metrics[0] = 0;
    GetSystemMetricsForDpi(0, 144);
    {
        static const DWORD styles[6] = {0x00CF0000u, 0x80800000u, 0x00C80000u, 0x00040000u, 0x40000000u, 0x80400000u};
        static const DWORD ex[4] = {0, 0x80u, 0x200u, 0x201u};
        int s, e;
        for (s = 0; s < 6; s++) {
            for (e = 0; e < 4; e++) {
                RECT rect = {100, 100, 300, 200};
                AdjustWindowRectExForDpi(&rect, styles[s], 1, ex[e], 144);
            }
        }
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
