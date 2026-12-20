/*
 * クラスの様式 CS_BYTEALIGNWINDOW・CS_BYTEALIGNCLIENT の縦断シナリオ (user32 の RegisterClassA)。体験版は
 * CS_OWNDC | CS_BYTEALIGNCLIENT のクラスで主のウィンドウを作る。
 *
 * 様式ごと (無し、CS_BYTEALIGNWINDOW、CS_BYTEALIGNCLIENT) に、隠れたポップアップと題名の欄のあるウィンドウを
 * 8 の倍数でない位置と大きさで作り、ウィンドウとクライアントの長方形 (画面の座標) を書く。RegisterClassA の答えが
 * 0 でないかも書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);

#define CS_OWNDC 0x0020u
#define CS_BYTEALIGNCLIENT 0x1000u
#define CS_BYTEALIGNWINDOW 0x2000u
#define WS_CAPTION 0x00C00000u
#define WS_SYSMENU 0x00080000u
#define WS_MINIMIZEBOX 0x00020000u

static LRESULT WINAPI window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void signed_value(int value) {
    if (value < 0) {
        put("-");
        put_hex((DWORD)(-value));
    } else {
        put_hex((DWORD)value);
    }
}

static void rects(const char *label, HWND hwnd) {
    RECT window, client;
    POINT origin;
    GetWindowRect(hwnd, &window);
    GetClientRect(hwnd, &client);
    origin.x = 0;
    origin.y = 0;
    ClientToScreen(hwnd, &origin);
    put(label);
    put(" window=");
    signed_value(window.left);
    put(",");
    signed_value(window.top);
    put(",");
    signed_value(window.right);
    put(",");
    signed_value(window.bottom);
    put(" client_origin=");
    signed_value(origin.x);
    put(",");
    signed_value(origin.y);
    put(" client_size=");
    signed_value(client.right);
    put(",");
    signed_value(client.bottom);
    put("\r\n");
}

static void one(const char *name, DWORD style, const char *class_name) {
    WNDCLASSA wc;
    ATOM atom;
    HWND popup, framed;
    HINSTANCE instance = GetModuleHandleA(NULL);
    char label[64];
    DWORD i, n;
    wc.style = style;
    wc.proc = window_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = class_name;
    atom = RegisterClassA(&wc);
    put(name);
    put(" registered=");
    put_hex((DWORD)(atom != 0));
    popup = CreateWindowExA(0, class_name, "p", WS_POPUP, 3, 5, 101, 50, NULL, NULL, instance, NULL);
    framed = CreateWindowExA(0, class_name, "f", WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, 11, 7, 203, 151, NULL, NULL, instance, NULL);
    put("\r\n");
    for (n = 0; name[n] != 0 && n < 40; n++) {
        label[n] = name[n];
    }
    for (i = 0; ".popup"[i] != 0; i++) {
        label[n + i] = ".popup"[i];
    }
    label[n + i] = 0;
    rects(label, popup);
    for (i = 0; ".framed"[i] != 0; i++) {
        label[n + i] = ".framed"[i];
    }
    label[n + i] = 0;
    rects(label, framed);
    DestroyWindow(popup);
    DestroyWindow(framed);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bytealign: start\r\n");
    one("plain", CS_OWNDC, "SakeAlignPlain");
    one("window", CS_OWNDC | CS_BYTEALIGNWINDOW, "SakeAlignWindow");
    one("client", CS_OWNDC | CS_BYTEALIGNCLIENT, "SakeAlignClient");
    put("bytealign: end\r\n");
    ExitProcess(42);
}
