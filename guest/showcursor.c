/*
 * カーソルの表示の数の縦断シナリオ (user32 の ShowCursor)。古い体験版 (113f) は起動の途中で ShowCursor(FALSE) を呼ぶ。
 *
 * ShowCursor を FALSE・FALSE・TRUE・TRUE・TRUE・FALSE の順に呼び、それぞれの答え (新しい表示の数) と最後のエラー (前に
 * 1234 にする) を書く。
 */
#include "out.h"

IMPORT int WINAPI ShowCursor(BOOL show);

#define MARK 1234u

static void call(const char *name, BOOL show) {
    int count;
    SetLastError(MARK);
    count = ShowCursor(show);
    put(name);
    put("=");
    put_hex((DWORD)count);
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
