/*
 * GetSystemMetrics の、プロセスで最初の一度だけ最後のエラーを 0 にする呼び出しの縦断シナリオ (user32):
 *
 * - 吉里吉里2 と同じく GetKeyboardType と LoadStringA (無い文字列) を先に呼んでから、プロセスで最初の
 *   GetSystemMetrics (SM_MIDEASTENABLED 0x4A、`first.`)。
 * - SM_CXSIZE (0x1E) の他の全ての番号 (0x2006 から下へ 0 まで、-1 から -0x10000 まで、0x10000 から 0x2007 まで)
 *   を呼び、最後のエラーを 0 にした番号だけを書く (`zero.番号`)。
 * - 最後に SM_CXSIZE (`size.`): 0 にするなら、他のどの番号も SM_CXSIZE と同じ一度だけの準備をしない。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT int WINAPI GetKeyboardType(int which);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT int WINAPI LoadStringA(HANDLE instance, DWORD id, char *buffer, int size);

#define MARK 1234u
#define SIZE 0x1E

static char buffer[0x400];

static void probe(int index) {
    if (index == SIZE) {
        return;
    }
    SetLastError(MARK);
    GetSystemMetrics(index);
    if (GetLastError() == 0) {
        put("zero.");
        put_hex((DWORD)index);
        put("\r\n");
    }
}

void entry(void) {
    int index;
    int value;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("keyboard", (DWORD)GetKeyboardType(0));
    SetLastError(MARK);
    line("string", (DWORD)LoadStringA(GetModuleHandleA(NULL), 0xFF44, buffer, sizeof buffer));
    line("string.error", GetLastError());
    SetLastError(MARK);
    value = GetSystemMetrics(0x4A);
    line("first", (DWORD)value);
    line("first.error", GetLastError());
    for (index = 0x2006; index >= 0; index--) {
        probe(index);
    }
    for (index = -1; index >= -0x10000; index--) {
        probe(index);
    }
    for (index = 0x10000; index >= 0x2007; index--) {
        probe(index);
    }
    SetLastError(MARK);
    value = GetSystemMetrics(SIZE);
    line("size", (DWORD)value);
    line("size.error", GetLastError());
    put("metricfirst: exit\r\n");
    ExitProcess(42);
}
