/*
 * manifest の dpiAware・dpiAwareness が決める、始めのプロセスの意識を書く。資源 (manifest) だけが違う複数の実行ファイルにする。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"
#include "dpiprobe.h"

IMPORT BOOL WINAPI SetProcessDPIAware(void);

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpimani: start\r\n");
    state();
    window_context("window", window());
    SetLastError(MARK);
    answer("set.aware", (DWORD)SetProcessDPIAware());
    set_process(0xfffffffcu);
    state();
    set_thread(0xffffffffu);
    ExitProcess(42);
}
