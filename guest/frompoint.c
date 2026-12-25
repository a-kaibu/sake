/*
 * 画面の点の下のウィンドウを尋ねる縦断シナリオ (user32 の WindowFromPoint)。体験版 c02c の Delphi の VCL は、暇になるたびに GetCursorPos の
 * 点を渡す。他のアプリのウィンドウに隠れない最も手前 (WS_EX_TOPMOST) のポップアップの、子・隠れた子・止めた子・HTTRANSPARENT を
 * 答える子 (重なる兄弟の上)・STATIC (SS_NOTIFY) と BUTTON を受け継いだ孫の点で、答えと、尋ねる間に届く WM_NCHITTEST と、最後のエラーを書く。
 */
#include "winlog.h"
#include "derived.h"

IMPORT HWND WINAPI WindowFromPoint(POINT point);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);

#define CHILD 0x44000000u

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
    WNDCLASSA wc = {0};
    wc.proc = proc;
    wc.instance = module;
    wc.background = (HBRUSH)16;
    wc.class_name = name;
    put_value(name, RegisterClassA(&wc) != 0);
    put("\r\n");
}

static void derive(const char *base, const char *derived, int slot) {
    WNDCLASSA wc;
    GetClassInfoA(NULL, base, &wc);
    inherited[slot] = wc.proc;
    wc.style = 0xB;
    wc.proc = derived_proc;
    wc.instance = module;
    wc.class_name = derived;
    put_value(derived, RegisterClassA(&wc) != 0);
    put("\r\n");
}

static HWND child(const char *name, int slot, const char *class_name, DWORD style, int x, int y, int cx, int cy, HWND parent) {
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
    HWND one;
    HWND label;
    HWND stopped;
    HWND under;
    HWND clear;
    HWND button;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("frompoint: start\r\n");
    module = GetModuleHandleA(NULL);
    add("SakePlain", naming_proc);
    add("SakeClear", clear_proc);
    derive("STATIC", "SakeLabel", 2);
    derive("BUTTON", "SakeButton", 7);
    name_next(0, "top");
    top = CreateWindowExA(8, "SakePlain", "top", 0x86000000u, 200, 200, 300, 200, NULL, NULL, module, NULL);
    ShowWindow(top, 1);
    put_value("ex_style", (DWORD)GetWindowLongA(top, GWL_EXSTYLE));
    put("\r\n");
    one = child("child", 1, "SakePlain", CHILD, 10, 10, 140, 60, top);
    label = child("label", 2, "SakeLabel", 0x44000180u, 5, 5, 20, 20, one);
    stopped = child("stopped", 3, "SakePlain", CHILD, 150, 10, 100, 60, top);
    /* 先に作った兄弟が手前になる。 */
    clear = child("clear", 5, "SakeClear", CHILD, 170, 110, 40, 20, top);
    under = child("under", 4, "SakePlain", CHILD, 150, 100, 100, 60, top);
    button = child("button", 7, "SakeButton", 0x44010000u, 30, 30, 97, 21, one);
    CreateWindowExA(0, "SakePlain", "hidden", CHILD, 10, 100, 100, 60, top, NULL, module, NULL);
    ShowWindow(one, 5);
    ShowWindow(label, 5);
    ShowWindow(stopped, 5);
    ShowWindow(under, 5);
    ShowWindow(clear, 5);
    ShowWindow(button, 5);
    logging = 1;
    at("top", 205, 205);
    at("child", 214, 264);
    at("label", 220, 220);
    at("button", 245, 245);
    at("hidden", 220, 310);
    at("enabled", 360, 220);
    put_value("disable", (DWORD)EnableWindow(stopped, 0));
    put(" ");
    put_value("disable.again", (DWORD)EnableWindow(stopped, 0));
    put("\r\n");
    at("stopped", 360, 220);
    put_value("enable", (DWORD)EnableWindow(stopped, 1));
    put(" ");
    put_value("enable.again", (DWORD)EnableWindow(stopped, 1));
    put("\r\n");
    at("under", 355, 305);
    at("clear", 375, 315);
    at("corner", 499, 399);
    at("outside", -30000, -30000);
    logging = 0;
    DestroyWindow(top);
    logging = 1;
    at("destroyed", -30000, -30000);
    put("frompoint: end\r\n");
    ExitProcess(42);
}
