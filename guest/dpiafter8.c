/*
 * 全ての番号の GetSystemMetricsForDpi の後の最初の SM_CXSIZE の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"

IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u

void entry(void) {
    static unsigned metrics[126];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpiafter8: start\r\n");
    int index;
    metrics[0] = 0;
    for (index = 0; index <= 96; index++) {
        if (index != 93) {
            GetSystemMetricsForDpi(index, 144);
        }
    }
    SetLastError(MARK);
    line("size", (DWORD)(GetSystemMetrics(0x1E) > 0));
    line("error", GetLastError());
    ExitProcess(42);
}
