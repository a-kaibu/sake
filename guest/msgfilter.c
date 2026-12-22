/*
 * ChangeWindowMessageFilter (user32)。体験版 c02c の Inno Setup の子 trial.tmp は GetProcAddress で引き、親の窓との間で
 * 使うメッセージを整合性の低いプロセスからも受け取れるようにする。
 *
 * メッセージ (WM_COPYDATA、登録したメッセージ、0、WM_USER、0xFFFF より大きい値) と指定 (MSGFLT_ADD 1、MSGFLT_REMOVE 2、
 * 0、3) の組ごとに、答えと最後のエラー (呼ぶ前に 1234 にする) を書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI ChangeWindowMessageFilter(UINT message, DWORD flag);
IMPORT UINT WINAPI RegisterWindowMessageA(const char *name);

#define MARK 1234u

static void ask(const char *name, UINT message, DWORD flag) {
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = ChangeWindowMessageFilter(message, flag);
    error = GetLastError();
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    UINT registered;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("msgfilter: start\r\n");
    registered = RegisterWindowMessageA("SakeMsgFilterProbe");
    line("registered.nonzero", registered != 0);
    ask("copydata.add", 0x4A, 1);
    ask("copydata.add.again", 0x4A, 1);
    ask("copydata.remove", 0x4A, 2);
    ask("copydata.remove.again", 0x4A, 2);
    ask("registered.add", registered, 1);
    ask("registered.remove", registered, 2);
    ask("user.add", 0x400, 1);
    ask("zero.add", 0, 1);
    ask("big.add", 0x10000, 1);
    ask("copydata.flag0", 0x4A, 0);
    ask("copydata.flag3", 0x4A, 3);
    put("msgfilter: end\r\n");
    ExitProcess(42);
}
