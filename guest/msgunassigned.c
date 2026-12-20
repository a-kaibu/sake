/*
 * システムのメッセージに無い番号の FormatMessageA・FormatMessageW の縦断シナリオ (kernel32)。古いゲームは
 * FROM_SYSTEM | ARGUMENT_ARRAY | IGNORE_INSERTS (0x3200) で、どの機能にも割り当てられていない番号を問う。
 *
 * - <名前>.a・<名前>.w: 返った長さ、最後のエラーと、入れ物の先頭 (何も書かなければ 'Z' のまま)。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI FormatMessageA(DWORD flags, const void *source, DWORD id, DWORD language, char *buffer, DWORD size, void *arguments);
IMPORT DWORD WINAPI FormatMessageW(DWORD flags, const void *source, DWORD id, DWORD language, WCHAR *buffer, DWORD size, void *arguments);

#define MARK 1234u
#define FLAGS 0x3200u

static char bytes[0x400];
static WCHAR units[0x400];

static void ask(const char *name, DWORD id) {
    DWORD n;
    bytes[0] = 'Z';
    SetLastError(MARK);
    n = FormatMessageA(FLAGS, NULL, id, 0, bytes, sizeof bytes, NULL);
    put(name);
    put(".a=");
    put_hex(n);
    put(" error=");
    put_hex(GetLastError());
    put(" first=");
    put_hex((unsigned char)bytes[0]);
    put("\r\n");
    units[0] = 'Z';
    SetLastError(MARK);
    n = FormatMessageW(FLAGS, NULL, id, 0, units, sizeof units / sizeof units[0], NULL);
    put(name);
    put(".w=");
    put_hex(n);
    put(" error=");
    put_hex(GetLastError());
    put(" first=");
    put_hex(units[0]);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("msgunassigned: start\r\n");
    ask("id4c783afb", 0x4C783AFBu);
    put("msgunassigned: exit\r\n");
    ExitProcess(42);
}
