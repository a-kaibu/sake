/*
 * SystemParametersInfoForDpi をプロセスで最初の user32 の呼び出しにしたときの最後のエラーと、その後の最初の SM_CXSIZE の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"

IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u

void entry(void) {
    static unsigned metrics[126];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpiafter5: start\r\n");
    metrics[0] = 504;
    SetLastError(MARK);
    line("spi", (DWORD)SystemParametersInfoForDpi(0x29, 504, &metrics[0], 0, 144));
    line("error", GetLastError());
    SetLastError(MARK);
    line("size", (DWORD)(GetSystemMetrics(0x1E) > 0));
    line("error", GetLastError());
    ExitProcess(42);
}
