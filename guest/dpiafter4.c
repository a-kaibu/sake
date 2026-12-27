/*
 * SystemParametersInfoForDpi をプロセスで最初の user32 の呼び出しにしたときの最後のエラーと、その後の最初の GetSystemMetrics の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT DWORD WINAPI GetCurrentProcessId(void);

#define MARK 1234u

void entry(void) {
    static unsigned font[23];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpiafter4: start\r\n");
    SetLastError(MARK);
    line("spi", (DWORD)SystemParametersInfoForDpi(0x1F, 92, &font[0], 0, 144));
    line("error", GetLastError());
    SetLastError(MARK);
    line("screen", (DWORD)(GetSystemMetrics(0) > 0));
    line("error", GetLastError());
    SetLastError(MARK);
    line("size", (DWORD)(GetSystemMetrics(0x1E) > 0));
    line("error", GetLastError());
    SetLastError(MARK);
    line("process.dpi", GetSystemDpiForProcess(OpenProcess(0x1000u, FALSE, GetCurrentProcessId())));
    line("error", GetLastError());
    ExitProcess(42);
}
