/*
 * パイプの GetFileInformationByHandleEx の FileNameInfo (rg.exe は標準の流れが端末のパイプかを名前で調べる)。
 *
 * 一行は、呼び出しの名、答え、最後のエラー (呼ぶ前は MARK)、名前の長さ (バイト) と初めの単位。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    DWORD length;
    WCHAR name[260];
} NAME_INFO;

IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, void *security, DWORD size);
IMPORT BOOL WINAPI GetFileInformationByHandleEx(HANDLE file, int info_class, void *info, DWORD size);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);

#define MARK 1234u

static void query(const char *what, HANDLE handle) {
    static NAME_INFO info;
    BOOL got;
    DWORD error, i;
    info.length = MARK;
    for (i = 0; i < 4; i++) info.name[i] = 0;
    SetLastError(MARK);
    got = GetFileInformationByHandleEx(handle, 2, &info, sizeof info);
    error = GetLastError();
    put(what);
    put(": ");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put(" length=");
    put_hex(info.length);
    put(" first=");
    put_hex(info.name[0]);
    put("\r\n");
}

void entry(void) {
    HANDLE read = NULL, write = NULL;
    out = GetStdHandle((DWORD)-11);
    CreatePipe(&read, &write, NULL, 0);
    query("read", read);
    query("write", write);
    CloseHandle(read);
    CloseHandle(write);
    query("closed", write);
    put("pipename: end\r\n");
    ExitProcess(42);
}
