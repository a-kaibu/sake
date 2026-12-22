/*
 * アクセラレータの表の関数が、プロセスで最初の GetSystemMetrics の準備 (guest/metricfirst.c) を済ませるか。
 * 全てを先に呼んでから AdjustWindowRectEx を呼び、最後のエラーが 0 になれば、どれも準備を済ませていない。
 */
#include "out.h"
#include "user.h"

typedef struct {
    unsigned char flags;
    unsigned short key;
    unsigned short command;
} ACCEL;

typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI CreateAcceleratorTableA(const ACCEL *rows, int count);
IMPORT HANDLE WINAPI CreateAcceleratorTableW(const ACCEL *rows, int count);
IMPORT int WINAPI CopyAcceleratorTableA(HANDLE table, ACCEL *rows, int count);
IMPORT int WINAPI CopyAcceleratorTableW(HANDLE table, ACCEL *rows, int count);
IMPORT BOOL WINAPI DestroyAcceleratorTable(HANDLE table);
IMPORT HANDLE WINAPI LoadAcceleratorsA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadAcceleratorsW(HANDLE instance, const WCHAR *name);
IMPORT int WINAPI TranslateAcceleratorA(HWND hwnd, HANDLE table, MSG *msg);
IMPORT int WINAPI TranslateAcceleratorW(HWND hwnd, HANDLE table, MSG *msg);
IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD exstyle);

#define MARK 1234u

void entry(void) {
    static ACCEL rows[2];
    static ACCEL copied[2];
    static MSG msg;
    RECT rect = {0, 0, 640, 480};
    HANDLE first;
    HANDLE second;
    DWORD sum;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    rows[0].flags = 1;
    rows[0].key = 0x41;
    rows[0].command = 5;
    rows[1].key = 0x42;
    rows[1].command = 6;
    msg.message = 0x0100u;
    msg.wparam = 0x43;
    SetLastError(MARK);
    first = CreateAcceleratorTableA(rows, 2);
    second = CreateAcceleratorTableW(rows, 2);
    sum = (DWORD)CopyAcceleratorTableA(first, copied, 2);
    sum += (DWORD)CopyAcceleratorTableW(second, copied, 2);
    sum += LoadAcceleratorsA(GetModuleHandleA(NULL), (LPCSTR)7) != NULL;
    sum += LoadAcceleratorsW(GetModuleHandleA(NULL), (const WCHAR *)7) != NULL;
    sum += (DWORD)TranslateAcceleratorA(NULL, first, &msg);
    sum += (DWORD)TranslateAcceleratorW(NULL, second, &msg);
    sum += (DWORD)DestroyAcceleratorTable(first);
    sum += (DWORD)DestroyAcceleratorTable(second);
    line("sum", sum);
    line("before", GetLastError());
    SetLastError(MARK);
    line("adjustex", (DWORD)AdjustWindowRectEx(&rect, 0x00CA0000u, FALSE, 0x100u));
    line("error", GetLastError());
    ExitProcess(42);
}
