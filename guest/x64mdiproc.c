/*
 * DefFrameProc と DefMDIChildProc (A と W) を x64 で呼ぶ。メッセージはハンドルも番地も運ばないもの。
 */
#include "out.h"
#include "user.h"

IMPORT LRESULT WINAPI DefFrameProcA(HWND hwnd, HWND client, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefMDIChildProcA(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefFrameProcW(HWND hwnd, HWND client, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefMDIChildProcW(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);

void entry(void) {
    WNDCLASSA wc = {0};
    HWND hwnd;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64mdiproc: start\r\n");
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "x64mdiproc";
    RegisterClassA(&wc);
    hwnd = CreateWindowExA(0, "x64mdiproc", "abc", 0x00CF0000u, 10, 10, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    /* WM_GETTEXTLENGTH。 */
    line("frame", (DWORD)DefFrameProcA(hwnd, NULL, 0x000E, 0, 0));
    line("child", (DWORD)DefMDIChildProcA(hwnd, 0x000E, 0, 0));
    line("frame.wide", (DWORD)DefFrameProcW(hwnd, NULL, 0x0400, 0, 0));
    line("child.wide", (DWORD)DefMDIChildProcW(hwnd, 0x0400, 0, 0));
    put("x64mdiproc: end\r\n");
    ExitProcess(42);
}
