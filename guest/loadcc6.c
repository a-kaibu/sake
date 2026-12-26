/*
 * Common-Controls 6 の manifest のある実行ファイルが comctl32 を名前で読み込む (kernel32 の LoadLibraryExW と LoadLibraryA)。
 * 読み込む前に読み込まれているか、読み込んだ後の最後のエラーと、GetModuleFileNameA のパスを出す。Notepad++ が読むのと同じ形。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef const unsigned short *LPCWSTR;

IMPORT HANDLE WINAPI LoadLibraryExW(LPCWSTR name, HANDLE file, DWORD flags);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);

#define MARK 1234u
#define SEARCH_SYSTEM32 0x800u

static const unsigned short NAME[] = {'c', 'o', 'm', 'c', 't', 'l', '3', '2', 0};

static void report(const char *tag, HANDLE module) {
    DWORD error = GetLastError();
    char path[260];
    DWORD length;
    put(tag);
    put("\r\n");
    line(" loaded", module != NULL);
    line(" error", error);
    if (module == NULL) {
        return;
    }
    length = GetModuleFileNameA(module, path, sizeof path);
    path[length < sizeof path ? length : sizeof path - 1] = 0;
    put(" path=");
    put(path);
    put("\r\n");
    line(" freed", (DWORD)FreeLibrary(module));
    line(" resident", GetModuleHandleA("comctl32.dll") != NULL);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadcc6: start\r\n");
    line("resident", GetModuleHandleA("comctl32.dll") != NULL);
    SetLastError(MARK);
    report("ex.search", LoadLibraryExW(NAME, NULL, SEARCH_SYSTEM32));
    SetLastError(MARK);
    report("ex.plain", LoadLibraryExW(NAME, NULL, 0));
    SetLastError(MARK);
    report("ansi", LoadLibraryA("comctl32.dll"));
    put("loadcc6: end\r\n");
    ExitProcess(42);
}
