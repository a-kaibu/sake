/*
 * メニューの項目の関数が、プロセスで最初の GetSystemMetrics の準備 (guest/metricfirst.c) を済ませるか。
 * 全てを先に呼んでから AdjustWindowRectEx を呼び、最後のエラーが 0 になれば、どれも準備を済ませていない。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;

#define MARK 1234u
#define BY_POSITION 0x0400u

IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI AppendMenuW(HMENU menu, UINT flags, UINT_PTR id, const WCHAR *name);
IMPORT BOOL WINAPI InsertMenuW(HMENU menu, UINT item, UINT flags, UINT_PTR id, const WCHAR *name);
IMPORT BOOL WINAPI ModifyMenuW(HMENU menu, UINT item, UINT flags, UINT_PTR id, const WCHAR *name);
IMPORT BOOL WINAPI InsertMenuItemA(HMENU menu, UINT item, BOOL by_position, const DWORD *info);
IMPORT BOOL WINAPI InsertMenuItemW(HMENU menu, UINT item, BOOL by_position, const DWORD *info);
IMPORT BOOL WINAPI SetMenuItemInfoW(HMENU menu, UINT item, BOOL by_position, const DWORD *info);
IMPORT BOOL WINAPI GetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, DWORD *info);
IMPORT BOOL WINAPI GetMenuItemInfoW(HMENU menu, UINT item, BOOL by_position, DWORD *info);
IMPORT int WINAPI GetMenuStringW(HMENU menu, UINT item, WCHAR *text, int size, UINT flags);
IMPORT BOOL WINAPI IsMenu(HMENU menu);
IMPORT BOOL WINAPI CheckMenuRadioItem(HMENU menu, UINT first, UINT last, UINT check, UINT flags);
IMPORT BOOL WINAPI SetMenuItemBitmaps(HMENU menu, UINT item, UINT flags, HANDLE unchecked, HANDLE checked);
IMPORT HMENU WINAPI LoadMenuW(HANDLE module, const WCHAR *name);
IMPORT HMENU WINAPI LoadMenuIndirectA(const void *bytes);
IMPORT HMENU WINAPI LoadMenuIndirectW(const void *bytes);
IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD exstyle);

void entry(void) {
    static const WCHAR name[] = {'x', 0};
    static const WCHAR bytes[] = {0, 0, 0x80, 5, 'a', 0};
    static DWORD info[12];
    RECT rect = {0, 0, 640, 480};
    WCHAR text[4];
    HMENU menu;
    DWORD sum;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    info[0] = 48;
    info[1] = 2;
    SetLastError(MARK);
    menu = CreatePopupMenu();
    sum = (DWORD)AppendMenuW(menu, 0, 1, name);
    sum += (DWORD)InsertMenuW(menu, 0, BY_POSITION, 2, name);
    sum += (DWORD)ModifyMenuW(menu, 0, BY_POSITION, 3, name);
    sum += (DWORD)InsertMenuItemA(menu, 0, 1, info);
    sum += (DWORD)InsertMenuItemW(menu, 0, 1, info);
    sum += (DWORD)SetMenuItemInfoW(menu, 0, 1, info);
    sum += (DWORD)GetMenuItemInfoA(menu, 0, 1, info);
    sum += (DWORD)GetMenuItemInfoW(menu, 0, 1, info);
    sum += (DWORD)GetMenuStringW(menu, 0, text, 4, BY_POSITION);
    sum += (DWORD)IsMenu(menu);
    sum += (DWORD)CheckMenuRadioItem(menu, 0, 3, 2, BY_POSITION);
    sum += (DWORD)SetMenuItemBitmaps(menu, 0, BY_POSITION, NULL, NULL);
    sum += LoadMenuIndirectA(bytes) != NULL;
    sum += LoadMenuIndirectW(bytes) != NULL;
    sum += LoadMenuW(NULL, (const WCHAR *)1) != NULL;
    line("sum", sum);
    line("before", GetLastError());
    SetLastError(MARK);
    line("adjustex", (DWORD)AdjustWindowRectEx(&rect, 0x00CA0000u, FALSE, 0x100u));
    line("error", GetLastError());
    ExitProcess(42);
}
