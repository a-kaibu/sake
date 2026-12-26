/*
 * エージェントの試験のアプリ (`sake agent` の `menu` の命令): 下の一覧と灰色の項目を持つメニューの行のあるウィンドウ。選んだ項目の
 * 名前を標準出力へ書き、"Exit" で終わる。
 *
 * 人 (かエージェント) が選ぶのを待つので、Windows 実機の golden は持たない。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT BOOL WINAPI IsDialogMessageA(HWND hwnd, MSG *msg);

#define CLASS_NAME "SakeAgentMenu"
#define WM_COMMAND 0x0111u
#define MF_STRING 0x0000u
#define MF_GRAYED 0x0001u
#define MF_POPUP 0x0010u
#define MF_SEPARATOR 0x0800u
#define ID_NEW 200
#define ID_GRAY 201
#define ID_FIRST 210
#define ID_SECOND 211
#define ID_EXIT 220
#define ID_GO 230

static HMENU menu_bar(void) {
    HMENU bar = CreateMenu();
    HMENU file = CreatePopupMenu();
    HMENU recent = CreatePopupMenu();
    AppendMenuA(recent, MF_STRING, ID_FIRST, "a.txt");
    AppendMenuA(recent, MF_SEPARATOR, 0, NULL);
    AppendMenuA(recent, MF_STRING, ID_SECOND, "b.txt");
    AppendMenuA(file, MF_STRING, ID_NEW, "&New");
    AppendMenuA(file, MF_SEPARATOR, 0, NULL);
    AppendMenuA(file, MF_POPUP, (UINT_PTR)recent, "&Recent");
    AppendMenuA(file, MF_GRAYED, ID_GRAY, "&Gray");
    AppendMenuA(file, MF_STRING, ID_EXIT, "E&xit");
    AppendMenuA(bar, MF_POPUP, (UINT_PTR)file, "&File");
    AppendMenuA(bar, MF_STRING, ID_GO, "&Go");
    return bar;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_COMMAND) {
        UINT id = wparam & 0xFFFFu;
        if (id == ID_NEW) {
            put("new\r\n");
        } else if (id == ID_FIRST) {
            put("a.txt\r\n");
        } else if (id == ID_SECOND) {
            put("b.txt\r\n");
        } else if (id == ID_GO) {
            put("go\r\n");
        } else if (id == ID_EXIT) {
            put("exit\r\n");
            DestroyWindow(hwnd);
        }
        return 0;
    }
    if (msg == WM_DESTROY) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND window;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(0);
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    window = CreateWindowExA(8, CLASS_NAME, "Editor", 0x00CF0000u, 40, 40, 300, 180, NULL, menu_bar(), module, NULL);
    ShowWindow(window, 10); /* SW_SHOWDEFAULT (アプリの WinMain の nCmdShow) */
    UpdateWindow(window);
    /* ダイアログの作りのアプリと同じ輪 (行のクリックも IsDialogMessageA を通る)。 */
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        if (!IsDialogMessageA(window, &msg)) {
            DispatchMessageA(&msg);
        }
    }
    ExitProcess(42);
}
