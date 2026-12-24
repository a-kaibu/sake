/*
 * コンソールでないハンドル (ファイル・パイプ・NUL・イベント・無いハンドル) への、コンソールの関数の縦断シナリオ。答え・最後のエラー
 * (呼ぶ前に 0x1234)・受け取り先の変わった語の数を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI GetConsoleMode(HANDLE console, DWORD *mode);
IMPORT BOOL WINAPI SetConsoleMode(HANDLE console, DWORD mode);
IMPORT BOOL WINAPI GetConsoleScreenBufferInfo(HANDLE console, void *info);
IMPORT BOOL WINAPI SetConsoleTextAttribute(HANDLE console, unsigned short attributes);
IMPORT BOOL WINAPI SetConsoleCursorPosition(HANDLE console, DWORD position);
IMPORT BOOL WINAPI WriteConsoleW(HANDLE console, const void *text, DWORD length, DWORD *written, void *reserved);
IMPORT BOOL WINAPI WriteConsoleA(HANDLE console, const void *text, DWORD length, DWORD *written, void *reserved);
IMPORT BOOL WINAPI ReadConsoleW(HANDLE console, void *text, DWORD length, DWORD *read, void *control);
IMPORT BOOL WINAPI ReadConsoleA(HANDLE console, void *text, DWORD length, DWORD *read, void *control);
IMPORT BOOL WINAPI GetNumberOfConsoleInputEvents(HANDLE console, DWORD *count);
IMPORT BOOL WINAPI FlushConsoleInputBuffer(HANDLE console);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, void *attributes, DWORD size);

#define SENTINEL 0x1234u
#define KEPT 0x77777777u

static DWORD room[64];

static void answer(const char *name, BOOL value) {
    DWORD error = GetLastError();
    int i;
    int changed = 0;
    for (i = 0; i < 64; i++) {
        changed += room[i] != KEPT;
        room[i] = KEPT;
    }
    put(" ");
    put(name);
    line("", (DWORD)value);
    line("  error", error);
    line("  changed", (DWORD)changed);
    SetLastError(SENTINEL);
}

static void every(const char *what, HANDLE handle) {
    int i;
    put(what);
    put("\r\n");
    for (i = 0; i < 64; i++) {
        room[i] = KEPT;
    }
    SetLastError(SENTINEL);
    answer("GetConsoleMode", GetConsoleMode(handle, room));
    answer("SetConsoleMode", SetConsoleMode(handle, 3));
    answer("SetConsoleMode.all", SetConsoleMode(handle, 0xFFFFFFFFu));
    answer("GetConsoleScreenBufferInfo", GetConsoleScreenBufferInfo(handle, room));
    answer("SetConsoleTextAttribute", SetConsoleTextAttribute(handle, 7));
    answer("SetConsoleTextAttribute.all", SetConsoleTextAttribute(handle, 0xFFFF));
    answer("SetConsoleCursorPosition", SetConsoleCursorPosition(handle, 0));
    answer("WriteConsoleW", WriteConsoleW(handle, L"ab", 2, room, NULL));
    answer("WriteConsoleW.none", WriteConsoleW(handle, L"ab", 0, room, NULL));
    answer("WriteConsoleW.uncounted", WriteConsoleW(handle, L"ab", 2, NULL, NULL));
    answer("WriteConsoleA", WriteConsoleA(handle, "ab", 2, room, NULL));
    answer("ReadConsoleW", ReadConsoleW(handle, room + 1, 4, room, NULL));
    answer("ReadConsoleW.none", ReadConsoleW(handle, room + 1, 0, room, NULL));
    answer("ReadConsoleW.uncounted", ReadConsoleW(handle, room + 1, 4, NULL, NULL));
    answer("ReadConsoleA", ReadConsoleA(handle, room + 1, 4, room, NULL));
    answer("GetNumberOfConsoleInputEvents", GetNumberOfConsoleInputEvents(handle, room));
    answer("FlushConsoleInputBuffer", FlushConsoleInputBuffer(handle));
}

void entry(void) {
    HANDLE read = NULL;
    HANDLE write = NULL;
    HANDLE made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreatePipe(&read, &write, NULL, 0);
    every("input", GetStdHandle((DWORD)-10));
    every("pipe.read", read);
    every("pipe.write", write);
    CloseHandle(read);
    CloseHandle(write);
    made = CreateFileA("conhandle.tmp", GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    every("file", made);
    CloseHandle(made);
    DeleteFileA("conhandle.tmp");
    made = CreateEventA(NULL, FALSE, FALSE, NULL);
    every("event", made);
    CloseHandle(made);
    every("null", NULL);
    every("closed", (HANDLE)0x7770);
    every("invalid", INVALID_HANDLE_VALUE);
    every("process", (HANDLE)-1);
    every("thread", (HANDLE)-2);
    ExitProcess(42);
}
