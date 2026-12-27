/*
 * プロセスの意識を GDI の拡大つきの非対応にした後の値と、SetProcessDPIAware、切り替えの前に作ったウィンドウを書く。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"
#include "dpiprobe.h"

IMPORT BOOL WINAPI SetProcessDPIAware(void);

void entry(void) {
    HWND early;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpiset: start\r\n");
    early = window();
    set_process(0x6011u);
    state();
    set_process(0x22u);
    SetLastError(MARK);
    answer("set.aware", (DWORD)SetProcessDPIAware());
    window_context("early", early);
    window_context("late", window());
    set_thread(0xfffffffbu);
    set_thread(0xfffffffcu);
    ExitProcess(42);
}
