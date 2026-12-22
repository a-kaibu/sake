/*
 * コンソールのコードページの縦断シナリオ (kernel32 の GetConsoleCP・GetConsoleOutputCP・GetOEMCP)。
 * コンソールのサブシステムのプログラムとして動かし、番号そのものではなく関係を書くので、地域の設定に依らない。
 *
 * - oem.follows_acp: GetACP が 932 なら GetOEMCP は 932、1252 なら 437。
 * - in・out: コンソールの入力と出力のコードページが GetOEMCP と同じ (起動した者が chcp していない新しいコンソール)。
 *   どれも成功は最後のエラー (呼ぶ前に 1234) を変えない。
 */
#include "win.h"
#include "out.h"

IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetACP(void);
IMPORT DWORD WINAPI GetOEMCP(void);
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
    DWORD acp = GetACP();
    DWORD oem;
    DWORD page;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(1234u);
    oem = GetOEMCP();
    answer("oem.follows_acp", acp == 932u ? oem == 932u : oem == 437u);
    SetLastError(1234u);
    page = GetConsoleCP();
    answer("in.same_as_oem", page == oem);
    SetLastError(1234u);
    page = GetConsoleOutputCP();
    answer("out.same_as_oem", page == oem);
    ExitProcess(42);
}
