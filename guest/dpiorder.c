/*
 * SetProcessDPIAware の後のスレッドと前に作ったウィンドウの文脈、SetProcessDpiAwarenessContext との順、切り替えたままの
 * スレッドと作ったウィンドウを書く。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"
#include "dpiprobe.h"

IMPORT BOOL WINAPI SetProcessDPIAware(void);

void entry(void) {
    HWND early, late, kept;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpiorder: start\r\n");
    SetLastError(MARK);
    SetThreadDpiAwarenessContext(HANDLE_OF(-4));
    kept = window();
    SetThreadDpiAwarenessContext(HANDLE_OF(0x80006010u));
    early = window();
    SetLastError(MARK);
    answer("set.aware", (DWORD)SetProcessDPIAware());
    state();
    window_context("early", early);
    window_context("kept", kept);
    set_process(0xfffffffcu);
    set_process(0xffffffffu);
    set_thread(0xffffffffu);
    set_thread(0x80006010u);
    set_thread(0x80006011u);
    SetLastError(MARK);
    answer("set.thread.stay", WORD_OF(SetThreadDpiAwarenessContext(HANDLE_OF(-1))));
    late = window();
    answer("set.thread.back", WORD_OF(SetThreadDpiAwarenessContext(HANDLE_OF(0x80006011u))));
    state();
    window_context("late", late);
    ExitProcess(42);
}
