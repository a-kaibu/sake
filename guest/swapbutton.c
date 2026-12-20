/*
 * SwapMouseButton(FALSE) の縦断シナリオ (user32)。体験版 47d8 は起動の途中で SwapMouseButton(FALSE) を呼ぶ。
 * システムの設定を変えないよう、TRUE は呼ばない (左右を入れ替えていない機械で FALSE を渡すことは何も変えない)。
 *
 * - swap.first・swap.again: 答え (前に入れ替えていたか) と、後の最後のエラー (前に 1234 にする)。
 * - adjust.error: 次に呼ぶ AdjustWindowRect の後の最後のエラー (SwapMouseButton がプロセスで一度だけの
 *   GetSystemMetrics の準備を済ませていなければ 0 になる)。
 * - metric.swap: GetSystemMetrics(SM_SWAPBUTTON)。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI SwapMouseButton(BOOL swap);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);

#define MARK 1234u
#define SM_SWAPBUTTON 23

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    RECT rect = {0, 0, 640, 480};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("swapbutton: start\r\n");
    SetLastError(MARK);
    put_value("swap.first", (DWORD)SwapMouseButton(FALSE));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("swap.again", (DWORD)SwapMouseButton(FALSE));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    AdjustWindowRect(&rect, 0x00CA0000u, FALSE);
    put_value("adjust.error", GetLastError());
    put("\r\n");
    put_value("metric.swap", (DWORD)GetSystemMetrics(SM_SWAPBUTTON));
    put("\r\n");
    put("swapbutton: end\r\n");
    ExitProcess(42);
}
