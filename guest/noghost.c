/*
 * DisableProcessWindowsGhosting (user32)。体験版 c02c の Inno Setup の子 trial.tmp は起動の初めに呼び、応答しない窓を
 * 幽霊の窓に替える働きをプロセスで止める。
 *
 * 呼ぶ前に最後のエラーを 1234 にして、呼んだ後の最後のエラーを書く (2 回)。
 */
#include "out.h"
#include "user.h"

IMPORT void WINAPI DisableProcessWindowsGhosting(void);

#define MARK 1234u

static void ask(const char *name) {
    SetLastError(MARK);
    DisableProcessWindowsGhosting();
    line(name, GetLastError());
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("noghost: start\r\n");
    ask("first.error");
    ask("again.error");
    put("noghost: end\r\n");
    ExitProcess(42);
}
