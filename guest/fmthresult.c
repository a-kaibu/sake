/*
 * Win32 の番号を包んだ HRESULT (0x8007xxxx) を FormatMessageW のシステムのメッセージで引くゲスト (7-Zip がエラーを出す
 * ときの引き方)。guest/formatmsg.c は日本語版の測定 (crates/sake/tests/nls.rs) と突き合わせるので、分けて置く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI FormatMessageW(DWORD flags, const void *source, DWORD id, DWORD language, WCHAR *buffer, DWORD size, void *arguments);

#define SYSTEM 0x3200u
#define MARK 1234u

static WCHAR units[600];

static void ask(const char *name, DWORD id) {
    DWORD n, i, error;
    SetLastError(MARK);
    n = FormatMessageW(SYSTEM, NULL, id, 0, units, 600, NULL);
    error = GetLastError();
    line(name, n);
    line("  error", error);
    for (i = 0; i < n; i++) {
        line("  unit", units[i]);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    ask("file_not_found", 0x80070002u);
    ask("denied", 0x80070005u);
    ask("parameter", 0x80070057u);
    ask("unknown", 0x8007FFFFu);
    ExitProcess(42);
}
