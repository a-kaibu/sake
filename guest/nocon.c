/*
 * コンソールを持たないプログラムの、コンソールのコードページの縦断シナリオ (kernel32 の GetConsoleCP・
 * GetConsoleOutputCP)。GUI のサブシステムで動かすので、プロセスにコンソールは無い。
 *
 * - それぞれを二度ずつ呼び、答えと最後のエラー (呼ぶ前に 1234) を書く。
 */
#include "win.h"
#include "out.h"

IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetConsoleCP(void);
IMPORT DWORD WINAPI GetConsoleOutputCP(void);

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    int round;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (round = 0; round < 2; round++) {
        SetLastError(1234u);
        answer("in", GetConsoleCP());
        SetLastError(1234u);
        answer("out", GetConsoleOutputCP());
    }
    ExitProcess(42);
}
