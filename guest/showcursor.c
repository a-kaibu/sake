/*
 * カーソルの表示の数の縦断シナリオ (user32 の ShowCursor)。古い体験版 (113f) は起動の途中で ShowCursor(FALSE) を呼ぶ。
 *
 * ShowCursor を FALSE・FALSE・TRUE・TRUE・TRUE・FALSE の順に呼び、それぞれの答え (新しい表示の数) を最初の数からの差で、
 * 最後のエラー (前に 1234 にする) と書く。最初の数はマウスの有無で変わる (マウスがあれば 0、無ければ -1。808 は -1、CI の
 * Windows は 0) ので、最初の数は 0 か -1 であることだけを書く。
 */
#include "out.h"

IMPORT int WINAPI ShowCursor(BOOL show);

#define MARK 1234u

static int first;
static int known;

static void call(const char *name, BOOL show) {
    int count;
    SetLastError(MARK);
    count = ShowCursor(show);
    if (!known) {
        first = show ? count - 1 : count + 1;
        known = 1;
        put("first.zero_or_minus_one=");
        put_hex((DWORD)(first == 0 || first == -1));
        put("\r\n");
    }
    put(name);
    put("=");
    put_hex((DWORD)(count - first));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showcursor: start\r\n");
    call("hide", FALSE);
    call("hide.again", FALSE);
    call("show", TRUE);
    call("show.again", TRUE);
    call("show.more", TRUE);
    call("hide.last", FALSE);
    put("showcursor: end\r\n");
    ExitProcess(42);
}
