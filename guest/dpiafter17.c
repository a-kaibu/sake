/*
 * 五つの DPI の SystemParametersInfoForDpi の後の SPI_GETNONCLIENTMETRICS と最初の SM_CXSIZE の最後のエラーを書く。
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
    put("dpiafter17: start\r\n");
    metrics[0] = 0;
    GetSystemMetricsForDpi(0, 144);
    {
        static const UINT dpis[6] = {96, 120, 144, 192, 50, 0};
        int i;
        for (i = 0; i < 5; i++) {
            metrics[0] = 504;
            SystemParametersInfoForDpi(0x29, 504, &metrics[0], 0, dpis[i]);
            SystemParametersInfoForDpi(0x1F, 92, &metrics[0], 0, dpis[i]);
            metrics[0] = 108;
            SystemParametersInfoForDpi(0x2D, 108, &metrics[0], 0, dpis[i]);
            SystemParametersInfoForDpi(0x30, 0, &metrics[0], 0, dpis[i]);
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
