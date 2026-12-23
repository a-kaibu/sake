/*
 * コンソールを持たないプログラムの、コンソールのコードページを変える縦断シナリオ (kernel32 の SetConsoleCP・SetConsoleOutputCP)。
 * GUI のサブシステムで動かすので、プロセスにコンソールは無い。使える番号と使えない番号の、答えと最後のエラー (呼ぶ前に 0x1234) を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI SetConsoleCP(DWORD page);
IMPORT BOOL WINAPI SetConsoleOutputCP(DWORD page);

static void answer(const char *name, BOOL value) {
    DWORD error = GetLastError();
    line(name, (DWORD)value);
    line(" error", error);
    SetLastError(0x1234u);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(0x1234u);
    answer("input.oem", SetConsoleCP(437));
    answer("output.oem", SetConsoleOutputCP(437));
    answer("input.zero", SetConsoleCP(0));
    answer("output.zero", SetConsoleOutputCP(0));
    answer("input.utf16", SetConsoleCP(1200));
    answer("output.utf16", SetConsoleOutputCP(1200));
    ExitProcess(42);
}
