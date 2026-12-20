/*
 * システムのディレクトリの DLL を完全な名前で読み込む縦断シナリオ (kernel32 の LoadLibraryA)。体験版は
 * C:\Windows\system32\usp10.dll と C:\Windows\system32\version.dll を完全な名前で読み込む。
 *
 * 名前の綴り (区切り、大文字と小文字) ごとに、答えが NULL か、名前だけで読み込んだハンドルと同じか、
 * GetModuleFileNameA が返すパス、最後のエラーを書く。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

#define MARK 1234u

static void load(const char *label, const char *name, const char *bare) {
    HANDLE got, plain;
    DWORD error;
    char path[300];
    SetLastError(MARK);
    got = LoadLibraryA(name);
    error = GetLastError();
    plain = GetModuleHandleA(bare);
    put("load.");
    put(label);
    put(" null=");
    put_hex((DWORD)(got == NULL));
    put(" error=");
    put_hex(error);
    put(" same_as_bare=");
    put_hex((DWORD)(got == plain));
    if (got != NULL) {
        DWORD len = GetModuleFileNameA(got, path, sizeof path);
        put(" path=");
        if (len < sizeof path) {
            path[len] = 0;
            put(path);
        }
    }
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadfull: start\r\n");
    load("version_full", "C:\\Windows\\system32\\version.dll", "version.dll");
    load("version_again", "C:\\Windows\\system32\\version.dll", "version.dll");
    load("version_bare", "version.dll", "version.dll");
    load("version_forward", "c:/windows/SYSTEM32/VERSION.DLL", "version.dll");
    load("user32_full", "C:\\Windows\\System32\\user32.dll", "user32.dll");
    load("usp10_full", "C:\\Windows\\system32\\usp10.dll", "usp10.dll");
    load("missing_full", "C:\\Windows\\system32\\sakenodll.dll", "sakenodll.dll");
    put("loadfull: end\r\n");
    ExitProcess(42);
}
