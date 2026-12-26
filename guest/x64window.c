/*
 * x64 のウィンドウとメッセージの縦断シナリオ: ウィンドウクラス、隠れたポップアップの作成と破棄、手続きに届く CREATESTRUCT、
 * SendMessage の 64 ビットの引数と答え、PostMessage とメッセージの循環、PostQuitMessage。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、実行のたびに変わる値 (ハンドル、
 * アトム、時刻、番地) を含めない。
 */
#include "out.h"

typedef void *HWND;
typedef void *HINSTANCE;
typedef unsigned int UINT;
typedef unsigned long long WPARAM;
typedef long long LPARAM;
typedef long long LRESULT;
typedef unsigned short ATOM;
typedef unsigned long long QWORD;

typedef LRESULT(WINAPI *WNDPROC)(HWND, UINT, WPARAM, LPARAM);

typedef struct {
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    void *icon;
    void *cursor;
    void *background;
    const char *menu_name;
    const char *class_name;
} WNDCLASSA;

typedef struct {
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    void *icon;
    void *cursor;
    void *background;
    const unsigned short *menu_name;
    const unsigned short *class_name;
} WNDCLASSW;

typedef struct {
    LONG x;
    LONG y;
} POINT;

typedef struct {
    HWND hwnd;
    UINT message;
    WPARAM wparam;
    LPARAM lparam;
    DWORD time;
    POINT pt;
} MSG;

typedef struct {
    void *create_params;
    HINSTANCE instance;
    void *menu;
    HWND parent;
    int cy;
    int cx;
    int y;
    int x;
    LONG style;
    const char *name;
    const char *class_name;
    DWORD ex_style;
} CREATESTRUCTA;

IMPORT HINSTANCE WINAPI GetModuleHandleA(const char *name);
IMPORT ATOM WINAPI RegisterClassA(const WNDCLASSA *wc);
IMPORT ATOM WINAPI RegisterClassW(const WNDCLASSW *wc);
IMPORT BOOL WINAPI UnregisterClassW(const unsigned short *name, HINSTANCE instance);
IMPORT BOOL WINAPI UnregisterClassA(const char *name, HINSTANCE instance);
IMPORT HWND WINAPI CreateWindowExA(DWORD ex_style, const char *class_name, const char *name, DWORD style, int x, int y, int cx,
                                   int cy, HWND parent, void *menu, HINSTANCE instance, void *param);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI IsWindow(HWND hwnd);
IMPORT LRESULT WINAPI DefWindowProcA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PostMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI GetMessageA(MSG *msg, HWND hwnd, UINT first, UINT last);
IMPORT LRESULT WINAPI DispatchMessageA(const MSG *msg);
IMPORT void WINAPI PostQuitMessage(int code);

#define WS_POPUP 0x80000000u
#define WM_CREATE 0x0001u
#define WM_NCCREATE 0x0081u
#define WM_APP 0x8000u

static void put_long(const char *name, QWORD value) {
    put(name);
    put("=");
    put_hex((DWORD)(value >> 32));
    put_hex((DWORD)value);
    put("\r\n");
}

static LRESULT WINAPI procedure(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    line("message", msg);
    if (msg == WM_NCCREATE || msg == WM_CREATE) {
        const CREATESTRUCTA *cs = (const CREATESTRUCTA *)lparam;
        put("name=");
        put(cs->name);
        put("\r\n");
        line("style", (DWORD)cs->style);
        line("cx", (DWORD)cs->cx);
        line("cy", (DWORD)cs->cy);
        put_long("param", (QWORD)cs->create_params);
    }
    if (msg == WM_APP) {
        put_long("wparam", wparam);
        put_long("lparam", (QWORD)lparam);
        return (LRESULT)-5;
    }
    if (msg == WM_APP + 1) {
        PostQuitMessage((int)wparam);
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HINSTANCE instance = GetModuleHandleA(0);
    static WNDCLASSA wc;
    wc.proc = procedure;
    wc.instance = instance;
    wc.class_name = "x64window";
    line("registered", RegisterClassA(&wc) != 0);
    HWND hwnd = CreateWindowExA(0, "x64window", "title", WS_POPUP, 10, 20, 300, 200, 0, 0, instance, (void *)0x12345678);
    line("created", hwnd != 0);
    put_long("answer", (QWORD)SendMessageA(hwnd, WM_APP, 0x89abcdefULL, (LPARAM)-2));
    PostMessageA(hwnd, WM_APP + 1, 42, 0);
    MSG msg;
    while (GetMessageA(&msg, 0, 0, 0) > 0) {
        DispatchMessageA(&msg);
    }
    line("quit", (DWORD)msg.wparam);
    DestroyWindow(hwnd);
    line("alive", IsWindow(hwnd));
    line("unregistered", UnregisterClassA("x64window", instance));
    static WNDCLASSW wide;
    wide.proc = wc.proc;
    wide.instance = instance;
    wide.class_name = L"x64windoww";
    line("registered.wide", RegisterClassW(&wide) != 0);
    line("unregistered.wide", UnregisterClassW(L"x64windoww", instance));
    ExitProcess(42);
}
