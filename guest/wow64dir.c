/*
 * 32 ビットのシステムのディレクトリ (kernel32 の GetSystemWow64DirectoryA)。体験版 c02c の Inno Setup の子が呼ぶ。
 *
 * 足りる入れ物、大きさ 0 と NULL、名前の長さちょうど (終わりの 0 が入らない)、1、名前の長さ + 1 の入れ物の戻り値と最後の
 * エラーと書いた名前、ディレクトリとしてあるかを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT DWORD WINAPI GetSystemWow64DirectoryA(char *buffer, DWORD size);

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

static void ask(const char *name, DWORD size) {
    char small[BIG];
    DWORD got;
    small[0] = 'Z';
    small[1] = 0;
    SetLastError(MARK);
    got = GetSystemWow64DirectoryA(small, size);
    result(name, got);
    put("  text=");
    put(small);
    put("\r\n");
}

void entry(void) {
    char full[BIG];
    DWORD len;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wow64dir: start\r\n");
    SetLastError(MARK);
    len = GetSystemWow64DirectoryA(full, BIG);
    result("full", len);
    line("full.length_matches", len == length(full));
    put("full.text=");
    put(full);
    put("\r\n");
    SetLastError(MARK);
    result("query", GetSystemWow64DirectoryA(NULL, 0));
    ask("zero", 0);
    ask("one", 1);
    ask("short", len);
    ask("exact", len + 1);
    SetLastError(MARK);
    result("attr", GetFileAttributesA(full));
    put("wow64dir: exit\r\n");
    ExitProcess(42);
}
