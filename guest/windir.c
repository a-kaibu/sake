/*
 * Windows のディレクトリの縦断シナリオ (kernel32 の GetWindowsDirectoryA)。NScripter は起動で
 * GetWindowsDirectoryA(入れ物, MAX_PATH) に "\temp\" を足して一時のディレクトリを作る。
 *
 * - 足りる入れ物: 返す長さ、書いた名前 (CI の Windows 実機は C:\Windows)、終わりの区切りの有無、最後のエラー。
 * - 大きさ 0 と NULL、名前の長さちょうど (終わりの 0 が入らない)、1、名前の長さ + 1 の入れ物。
 * - Windows のディレクトリと、その下の temp (NScripter が "\temp\" を足す) がディレクトリとしてあるか。
 * - システムのディレクトリ (GetSystemDirectoryA) も同じ入れ物で問い、ディレクトリとしてあるか。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetWindowsDirectoryA(char *buffer, DWORD size);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT DWORD WINAPI GetSystemDirectoryA(char *buffer, DWORD size);

#define MARK 1234u
#define BIG 300u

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
    char full[BIG];
    char small[BIG];
    DWORD n;
    DWORD len;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("windir: start\r\n");

    SetLastError(MARK);
    len = GetWindowsDirectoryA(full, BIG);
    result("full", len);
    line("full.length_matches", len == length(full));
    put("full.text=");
    put(full);
    put("\r\n");
    SetLastError(MARK);
    result("query", GetWindowsDirectoryA(NULL, 0));
    small[0] = 'Z';
    SetLastError(MARK);
    n = GetWindowsDirectoryA(small, len);
    result("short", n);
    line("short.untouched", small[0] == 'Z');
    SetLastError(MARK);
    n = GetWindowsDirectoryA(small, 1);
    result("one", n);
    line("one.untouched", small[0] == 'Z');
    SetLastError(MARK);
    n = GetWindowsDirectoryA(small, len + 1);
    result("exact", n);
    put("exact.text=");
    put(small);
    put("\r\n");
    SetLastError(MARK);
    result("attr.windir", GetFileAttributesA(full));
    full[len] = '\\';
    full[len + 1] = 't';
    full[len + 2] = 'e';
    full[len + 3] = 'm';
    full[len + 4] = 'p';
    full[len + 5] = 0;
    SetLastError(MARK);
    result("attr.temp", GetFileAttributesA(full));
    full[len + 5] = '\\';
    full[len + 6] = 0;
    SetLastError(MARK);
    result("attr.temp.slash", GetFileAttributesA(full));
    SetLastError(MARK);
    len = GetSystemDirectoryA(full, BIG);
    result("sys.full", len);
    line("sys.full.length_matches", len == length(full));
    put("sys.full.text=");
    put(full);
    put("\r\n");
    SetLastError(MARK);
    result("sys.query", GetSystemDirectoryA(NULL, 0));
    small[0] = 'Z';
    SetLastError(MARK);
    n = GetSystemDirectoryA(small, len);
    result("sys.short", n);
    line("sys.short.untouched", small[0] == 'Z');
    SetLastError(MARK);
    n = GetSystemDirectoryA(small, len + 1);
    result("sys.exact", n);
    SetLastError(MARK);
    result("sys.attr", GetFileAttributesA(full));
    put("windir: exit\r\n");
    ExitProcess(42);
}
