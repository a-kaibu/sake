/*
 * GetComputerNameExW (rg.exe は出力の中の場所の表し方に機械の名前を使う)。
 *
 * 機械の名前は環境で違うので、長さと中身でなく、答え・最後のエラー (呼ぶ前は MARK)・大きさの関係を出す。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI GetComputerNameExW(int format, WCHAR *buffer, DWORD *size);

#define MARK 1234u

static void show(const char *what, DWORD value) {
    put(what);
    put("=");
    put_hex(value);
    put(" ");
}

static void one(int format) {
    static WCHAR name[300];
    DWORD needed = 0, size, length = 0;
    BOOL got;
    show("format", (DWORD)format);
    SetLastError(MARK);
    got = GetComputerNameExW(format, NULL, &needed);
    show("probe", (DWORD)got);
    show("error", GetLastError());
    size = 300;
    SetLastError(MARK);
    got = GetComputerNameExW(format, name, &size);
    show("got", (DWORD)got);
    show("error", GetLastError());
    while (name[length]) length++;
    show("length.matches", size == length && needed == length + 1);
    size = length;
    SetLastError(MARK);
    got = GetComputerNameExW(format, name, &size);
    show("short", (DWORD)got);
    show("error", GetLastError());
    show("short.needed", size == needed);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    one(0);
    one(1);
    one(4);
    one(5);
    put("computernameex: end\r\n");
    ExitProcess(42);
}
