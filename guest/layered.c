/*
 * 重ねるウィンドウ (WS_EX_LAYERED) の指定と、その画素の上の当たり (user32)。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int how);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT void *WINAPI CreateSolidBrush(DWORD color);
IMPORT BOOL WINAPI SetLayeredWindowAttributes(HWND hwnd, DWORD key, BYTE alpha, DWORD flags);
IMPORT BOOL WINAPI GetLayeredWindowAttributes(HWND hwnd, DWORD *key, BYTE *alpha, DWORD *flags);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT HWND WINAPI WindowFromPoint(POINT point);

#define MARK 1234

#define ASK(name, call)                     \
    do {                                    \
        DWORD result_, error_;              \
        SetLastError(MARK);                 \
        result_ = (DWORD)(call);            \
        error_ = GetLastError();            \
        line(name, result_);                \
        line(" error", error_);             \
    } while (0)

static HWND under, over;

static void attributes(HWND hwnd) {
    DWORD key = 0xCCCCCCCCu, flags = 0xCCCCCCCCu;
    BYTE alpha = 0xCC;
    ASK(" get", GetLayeredWindowAttributes(hwnd, &key, &alpha, &flags));
    line(" key", key);
    line(" alpha", alpha);
    line(" flags", flags);
}

static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

/* 二つのウィンドウが重なる点で当たるのは、上 (2) か下 (1) か他 (0) か。 */
static void hit(const char *name) {
    POINT point = {150, 150};
    HWND found;
    pump();
    found = WindowFromPoint(point);
    line(name, found == over ? 2u : found == under ? 1u : 0u);
}

void entry(void) {
    WNDCLASSA wc = {0}, red = {0};
    HWND plain, layer, child;
    GetSystemMetrics(0);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("layered: start\r\n");
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "layered";
    RegisterClassA(&wc);
    red = wc;
    red.class_name = "layeredred";
    red.background = CreateSolidBrush(0x000000FFu);
    RegisterClassA(&red);
    plain = CreateWindowExA(0, "layered", "p", 0x00CF0000u, 400, 10, 100, 80, NULL, NULL, wc.instance, NULL);
    layer = CreateWindowExA(0x00080000u, "layered", "l", 0x00CF0000u, 400, 100, 100, 80, NULL, NULL, wc.instance, NULL);
    child = CreateWindowExA(0, "layered", "c", 0x50000000u, 0, 0, 10, 10, plain, NULL, wc.instance, NULL);
    put("layered: new\r\n");
    attributes(layer);
    ASK("set.plain", SetLayeredWindowAttributes(plain, 0, 128, 2));
    ASK("set.child", SetLayeredWindowAttributes(child, 0, 128, 2));
    ASK("set.null", SetLayeredWindowAttributes(NULL, 0, 128, 2));
    ASK("set.stray", SetLayeredWindowAttributes((HWND)0x1234, 0, 128, 2));
    ASK("set.desktop", SetLayeredWindowAttributes(GetDesktopWindow(), 0, 128, 2));
    ASK("set.alpha", SetLayeredWindowAttributes(layer, 0x00112233, 128, 2));
    attributes(layer);
    ASK("set.key", SetLayeredWindowAttributes(layer, 0x00445566, 7, 1));
    attributes(layer);
    ASK("set.both", SetLayeredWindowAttributes(layer, 0xFF778899u, 9, 3));
    attributes(layer);
    ASK("set.none", SetLayeredWindowAttributes(layer, 0x00010203, 11, 0));
    attributes(layer);
    ASK("set.flags", SetLayeredWindowAttributes(layer, 0x00010203, 11, 4));
    attributes(layer);
    ASK("set.alpha.later", SetLayeredWindowAttributes(layer, 0x00010203, 55, 2));
    attributes(layer);
    {
        HWND first = CreateWindowExA(0x00080000u, "layered", "k", 0x00CF0000u, 400, 200, 100, 80, NULL, NULL, wc.instance, NULL);
        HWND none = CreateWindowExA(0x00080000u, "layered", "n", 0x00CF0000u, 400, 300, 100, 80, NULL, NULL, wc.instance, NULL);
        put("layered: key first\r\n");
        SetLayeredWindowAttributes(first, 0x00445566, 7, 1);
        attributes(first);
        put("layered: none first\r\n");
        ASK("set.first.none", SetLayeredWindowAttributes(none, 0x00445566, 7, 0));
        attributes(none);
    }
    ASK("get.plain", GetLayeredWindowAttributes(plain, NULL, NULL, NULL));
    ASK("get.null.all", GetLayeredWindowAttributes(layer, NULL, NULL, NULL));
    ASK("get.stray", GetLayeredWindowAttributes((HWND)0x1234, NULL, NULL, NULL));
    SetWindowLongA(layer, -20, 0);
    put("layered: removed\r\n");
    attributes(layer);
    SetWindowLongA(layer, -20, 0x00080000);
    put("layered: again\r\n");
    attributes(layer);

    under = CreateWindowExA(0x00000008u, "layered", "u", 0x80000000u, 100, 100, 100, 100, NULL, NULL, wc.instance, NULL);
    over = CreateWindowExA(0x00080008u, "layeredred", "o", 0x80000000u, 100, 100, 100, 100, NULL, NULL, wc.instance, NULL);
    ShowWindow(under, 5);
    UpdateWindow(under);
    ShowWindow(over, 5);
    UpdateWindow(over);
    hit("hit.unset");
    SetLayeredWindowAttributes(over, 0, 255, 2);
    hit("hit.opaque");
    SetLayeredWindowAttributes(over, 0, 128, 2);
    hit("hit.half");
    SetLayeredWindowAttributes(over, 0, 1, 2);
    hit("hit.faint");
    SetLayeredWindowAttributes(over, 0, 0, 2);
    hit("hit.clear");
    SetLayeredWindowAttributes(over, 0x000000FFu, 255, 1);
    hit("hit.keyed");
    SetLayeredWindowAttributes(over, 0x0000FF00u, 255, 1);
    hit("hit.other.key");
    SetLayeredWindowAttributes(over, 0xFF0000FFu, 255, 1);
    hit("hit.high.key");
    put("layered: end\r\n");
    ExitProcess(42);
}
