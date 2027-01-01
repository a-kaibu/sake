/* x64 の shcore の DPI の関数 (呼び出し規約と 64 bit の番地。広い範囲は guest/shcoredpi.c)。 */
#include "out.h"

IMPORT long WINAPI SetProcessDpiAwareness(int value);
IMPORT long WINAPI GetProcessDpiAwareness(void *process, DWORD *value);
IMPORT long WINAPI GetScaleFactorForMonitor(void *monitor, DWORD *scale);
IMPORT void *WINAPI MonitorFromWindow(void *window, DWORD flags);

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD value = 0xEEEEEEEEu;
    line("set", (DWORD)SetProcessDpiAwareness(2));
    line("get", (DWORD)GetProcessDpiAwareness(NULL, &value));
    line(" awareness", value);
    line("scale", (DWORD)GetScaleFactorForMonitor(MonitorFromWindow(NULL, 1), &value));
    line(" factor", value);
    ExitProcess(0);
}
