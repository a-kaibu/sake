/*
 * DLL を旗つきで読み込む縦断シナリオ (kernel32 の LoadLibraryExA):
 *
 * - LOAD_LIBRARY_AS_DATAFILE で、実行ファイルと同じ所の無いファイル (Delphi・C++Builder の実行時が
 *   言語の資源の DLL「<実行ファイル>.JPN」を探す形) と、無いディレクトリの中のファイル。
 * - 旗 0 で、無い DLL と表の DLL (LoadLibraryA と同じか)。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値 (NULL か) と最後のエラーを書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryExA(LPCSTR name, HANDLE file, DWORD flags);
IMPORT int WINAPI FreeLibrary(HANDLE module);

#define MARK 1234u
#define LOAD_LIBRARY_AS_DATAFILE 0x2u

static void loaded(const char *name, LPCSTR file, DWORD flags) {
    HANDLE got;
    DWORD error;
    SetLastError(MARK);
    got = LoadLibraryExA(file, NULL, flags);
    error = GetLastError();
    line(name, (DWORD)(got != NULL));
    put(name);
    put(".error=");
    put_hex(error);
    put("\r\n");
    if (got != NULL) {
        FreeLibrary(got);
    }
}

/* 実行ファイルのパスの、最後の区切りの後を `tail` にしたもの。 */
static void beside(char *path, const char *tail) {
    DWORD len = GetModuleFileNameA(NULL, path, 260);
    DWORD cut = 0;
    DWORD i;
    for (i = 0; i < len; i++) {
        if (path[i] == '\\') {
            cut = i + 1;
        }
    }
    for (i = 0; tail[i] != 0; i++) {
        path[cut + i] = tail[i];
    }
    path[cut + i] = 0;
}

void entry(void) {
    char path[300];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadex: start\r\n");
    beside(path, "loadex.JPN");
    loaded("data.missing", path, LOAD_LIBRARY_AS_DATAFILE);
    beside(path, "loadex.JA");
    loaded("data.missing_short", path, LOAD_LIBRARY_AS_DATAFILE);
    beside(path, "no-such-dir\\loadex.JPN");
    loaded("data.missing_dir", path, LOAD_LIBRARY_AS_DATAFILE);
    loaded("plain.missing", "no-such-module.dll", 0);
    loaded("plain.kernel32", "kernel32.dll", 0);
    put("loadex: exit\r\n");
    ExitProcess(42);
}
