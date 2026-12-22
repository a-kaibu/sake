/*
 * 画面の点の下のウィンドウを尋ねる縦断シナリオ (user32 の WindowFromPoint)。体験版 c02c の Delphi の VCL は、カーソルの形を決めるときに
 * GetCursorPos の点を渡す。子・孫・隠れた子・止めた子・HTTRANSPARENT を答える子 (重なる兄弟の上) の点で、答えと、尋ねる間に届く
 * WM_NCHITTEST と、最後のエラーを書く。
 */
#include "winlog.h"

IMPORT HWND WINAPI WindowFromPoint(POINT point);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);

#define CHILD 0x44000000u

static HINSTANCE module;

/* 当たりの問いに HTTRANSPARENT を答える手続き。 */
static LRESULT CALLBACK clear_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0084u && logging) {
        enter(hwnd, msg, wparam, lparam);
        leave(hwnd, msg, lparam, -1);
        return -1;
    }
    return naming_proc(hwnd, msg, wparam, lparam);
}

static void add(const char *name, WNDPROC proc) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)16;
    wc.menu_name = NULL;
    wc.class_name = name;
    put_value(name, RegisterClassA(&wc) != 0);
    put("\r\n");
}

static HWND window(const char *name, int slot, const char *class_name, DWORD style, int x, int y, int cx, int cy, HWND parent) {
    HWND made;
    name_next(slot, name);
    made = CreateWindowExA(0, class_name, name, style, x, y, cx, cy, parent, NULL, module, NULL);
    put_value(name, made != NULL);
    put("\r\n");
    return made;
}

static void at(const char *name, int x, int y) {
    POINT point;
    HWND found;
    point.x = x;
    point.y = y;
    call_begin(name);
    found = WindowFromPoint(point);
    call_end(name, found != NULL);
    put_window("  window", found);
    put("\r\n");
}

void entry(void) {
    HWND top;
    HWND child;
    HWND inner;
    HWND stopped;
    HWND under;
    HWND clear;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("frompoint: start\r\n");
    module = GetModuleHandleA(NULL);
    add("SakePlain", naming_proc);
    add("SakeClear", clear_proc);
    top = window("top", 0, "SakePlain", 0x80000000u, 200, 200, 300, 200, NULL);
    ShowWindow(top, 5);
    put_value("foreground", (DWORD)SetForegroundWindow(top));
    put("\r\n");
    child = window("child", 1, "SakePlain", CHILD, 10, 10, 100, 60, top);
    inner = window("inner", 2, "SakePlain", CHILD, 5, 5, 20, 20, child);
    window("hidden", 3, "SakePlain", CHILD, 10, 100, 100, 60, top);
    stopped = window("stopped", 4, "SakePlain", CHILD, 150, 10, 100, 60, top);
    under = window("under", 5, "SakePlain", CHILD, 150, 100, 100, 60, top);
    clear = window("clear", 6, "SakeClear", CHILD, 170, 110, 40, 20, top);
    ShowWindow(child, 5);
    ShowWindow(inner, 5);
    ShowWindow(stopped, 5);
    ShowWindow(under, 5);
    ShowWindow(clear, 5);
    drain();
    logging = 1;
    at("top", 205, 205);
    at("child", 250, 250);
    at("inner", 220, 220);
    at("hidden", 220, 310);
    at("enabled", 360, 220);
    EnableWindow(stopped, 0);
    at("stopped", 360, 220);
    at("under", 355, 305);
    at("clear", 375, 315);
    at("corner", 499, 399);
    at("outside", -5, -5);
    logging = 0;
    DestroyWindow(top);
    logging = 1;
    at("destroyed", -5, -5);
    put("frompoint: end\r\n");
    ExitProcess(42);
}
