/*
 * プロセスの ID と擬似ハンドルの縦断シナリオ (kernel32 の GetCurrentProcessId・GetCurrentProcess)。
 * 吉里吉里2 と NScripter (MSVC6 の C 実行時ライブラリ) が起動で呼ぶ。
 *
 * - id.nonzero・id.align: GetCurrentProcessId が 0 でないか、下位 2 ビット。最後のエラー。
 * - id.again: 二度目の値が同じか。id.thread: スレッドの ID と違うか。
 * - handle: GetCurrentProcess の値 (擬似ハンドル) と最後のエラー。handle.again: 二度目が同じか。
 *
 * ID の数値は実行ごとに変わるので書かない。各行の前に最後のエラーを 1234 にする。同じ実行ファイルを
 * Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT DWORD WINAPI GetCurrentThreadId(void);

#define MARK 1234u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    DWORD id;
    HANDLE handle;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("procid: start\r\n");
    SetLastError(MARK);
    id = GetCurrentProcessId();
    result("id.nonzero", id != 0);
    line("id.align", id & 3u);
    line("id.again", GetCurrentProcessId() == id);
    line("id.thread", GetCurrentThreadId() == id);
    SetLastError(MARK);
    handle = GetCurrentProcess();
    result("handle", (DWORD)handle);
    line("handle.again", GetCurrentProcess() == handle);
    put("procid: exit\r\n");
    ExitProcess(42);
}
