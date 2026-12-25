/*
 * x64 の環境変数 (W 版)・性能カウンタの周波数・ファイルの写像 (rg.exe は 1 つのファイルを写像して検索する)。
 *
 * 一行は、呼び出しの名、返った値の意味、最後のエラー (呼ぶ前は MARK)。番地は実行のたびに変わるので、NULL かどうかだけを出す。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI SetEnvironmentVariableW(const WCHAR *name, const WCHAR *value);
IMPORT DWORD WINAPI GetEnvironmentVariableW(const WCHAR *name, WCHAR *buffer, DWORD size);
IMPORT BOOL WINAPI QueryPerformanceFrequency(long long *frequency);
IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT BOOL WINAPI DeleteFileA(const char *name);
IMPORT HANDLE WINAPI CreateFileMappingW(HANDLE file, void *security, DWORD protect, DWORD high, DWORD low, const WCHAR *name);
IMPORT void *WINAPI MapViewOfFile(HANDLE mapping, DWORD access, DWORD high, DWORD low, __SIZE_TYPE__ len);
IMPORT BOOL WINAPI UnmapViewOfFile(const void *view);

#define MARK 1234u

static void show(const char *what, DWORD value) {
    DWORD error = GetLastError();
    put(what);
    put(": ");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void environment(void) {
    static const WCHAR name[] = {'S', 'A', 'K', 'E', '_', 'X', 0};
    static const WCHAR value[] = {'a', 0x65E5, 0};
    WCHAR got[8];
    DWORD length;
    SetLastError(MARK);
    show("get.absent", GetEnvironmentVariableW(name, got, 8));
    SetLastError(MARK);
    show("set", SetEnvironmentVariableW(name, value));
    SetLastError(MARK);
    show("size", GetEnvironmentVariableW(name, NULL, 0));
    SetLastError(MARK);
    length = GetEnvironmentVariableW(name, got, 8);
    show("get", length);
    show("get.units", length == 2 ? (DWORD)got[0] << 16 | got[1] : 0);
    SetLastError(MARK);
    show("remove", SetEnvironmentVariableW(name, NULL));
    SetLastError(MARK);
    show("get.removed", GetEnvironmentVariableW(name, got, 8));
}

static void mapping(void) {
    HANDLE file, map;
    char *view;
    DWORD written = 0;
    file = CreateFileA("x64mapping.bin", 0xC0000000u, 3, NULL, 2, 0, NULL);
    WriteFile(file, "mapped", 6, &written, NULL);
    CloseHandle(file);
    file = CreateFileA("x64mapping.bin", 0x80000000u, 3, NULL, 3, 0, NULL);
    SetLastError(MARK);
    map = CreateFileMappingW(file, NULL, 2, 0, 0, NULL);
    show("create", map != NULL);
    SetLastError(MARK);
    view = MapViewOfFile(map, 4, 0, 0, 0);
    show("view", view != NULL);
    show("view.first", view != NULL ? (DWORD)view[0] : 0);
    show("view.last", view != NULL ? (DWORD)view[5] : 0);
    SetLastError(MARK);
    show("unmap", UnmapViewOfFile(view));
    SetLastError(MARK);
    show("unmap.again", UnmapViewOfFile(view));
    CloseHandle(map);
    CloseHandle(file);
    DeleteFileA("x64mapping.bin");
}

void entry(void) {
    long long frequency = 0;
    out = GetStdHandle((DWORD)-11);
    environment();
    SetLastError(MARK);
    show("frequency", QueryPerformanceFrequency(&frequency));
    show("frequency.positive", frequency > 0);
    mapping();
    put("x64mapping: end\r\n");
    ExitProcess(42);
}
