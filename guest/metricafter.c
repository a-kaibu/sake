/*
 * GetSysColor・RegisterWindowMessageW・GetDpiForSystem・GetDpiForWindow を先に呼んでから、プロセスで最初の GetSystemMetrics (SM_CXSCREEN) と最初の
 * SM_CXSIZE が最後のエラーを 0 にするか (Notepad++ の起動の順)。各呼び出しの前に最後のエラーを 1234 にする。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetSysColor(int index);
IMPORT DWORD WINAPI RegisterWindowMessageW(const unsigned short *name);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT DWORD WINAPI GetDpiForSystem(void);
IMPORT DWORD WINAPI GetDpiForWindow(HANDLE window);

#define MARK 1234u

static const unsigned short NAME[] = {'s', 'a', 'k', 'e', '.', 'm', 'e', 't', 'r', 'i', 'c', 0};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("metricafter: start\r\n");
    GetSysColor(5);
    GetDpiForSystem();
    GetDpiForWindow(NULL);
    line("registered", (DWORD)(RegisterWindowMessageW(NAME) >= 0xC000));
    SetLastError(MARK);
    line("screen", (DWORD)(GetSystemMetrics(0) > 0));
    line("error", GetLastError());
    SetLastError(MARK);
    line("size", (DWORD)(GetSystemMetrics(0x1E) > 0));
    line("error", GetLastError());
    put("metricafter: end\r\n");
    ExitProcess(42);
}
