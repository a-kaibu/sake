/*
 * W のクラスの API (user32): RegisterClassW、GetClassInfoW、CallWindowProcW、SendNotifyMessageW。
 *
 * 呼び出しごとに、手続きが受けたメッセージ、答え、最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;
typedef const WCHAR *LPCWSTR;

typedef struct {
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    HICON icon;
    HCURSOR cursor;
    HBRUSH background;
    LPCWSTR menu_name;
    LPCWSTR class_name;
} WNDCLASSW;

IMPORT HINSTANCE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT ATOM WINAPI RegisterClassW(const WNDCLASSW *wc);
IMPORT BOOL WINAPI GetClassInfoW(HINSTANCE instance, LPCWSTR name, WNDCLASSW *wc);
IMPORT LRESULT WINAPI CallWindowProcW(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI SendNotifyMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI SendNotifyMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, LPCWSTR class_name, LPCWSTR name, DWORD style, int x, int y, int cx,
                                   int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define MARK 1234u

static BOOL watching;
static BOOL sweeping;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (sweeping) {
        return 0;
    }
    if (watching) {
        put(" ");
        put_hex(msg);
        put("(");
        put_hex((DWORD)wparam);
        put(",");
        if (msg == 0x000Cu) {
            put("text");
        } else {
            put_hex((DWORD)lparam);
        }
        put(")");
    }
    if (msg >= WM_APP) {
        return 77;
    }
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

/* A のウィンドウの手続き。 */
static LRESULT CALLBACK proc_a(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (sweeping) {
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void call(const char *what) {
    put(what);
    put(":");
    watching = TRUE;
    SetLastError(MARK);
}

static void answered(DWORD value) {
    DWORD error = GetLastError();
    watching = FALSE;
    put(" = ");
    put_hex(value);
    put(" ");
    put_hex(error);
    put("\r\n");
}

/* 0 から 0x3FF の番号を lParam 0 で知らせ、断られた番号の範囲と最後のエラーを書く。 */
static void sweep(const char *what, BOOL(WINAPI *notify)(HWND, UINT, WPARAM, LPARAM), HWND window) {
    UINT msg, first = 0;
    DWORD held_error = 0;
    put(what);
    put(":");
    sweeping = TRUE;
    for (msg = 0; msg <= 0x400u; msg++) {
        DWORD error = 0;
        if (msg < 0x400u) {
            SetLastError(MARK);
            if (!notify(window, msg, 0, 0)) {
                error = GetLastError();
            }
        }
        if (error != held_error) {
            if (held_error != 0) {
                put(" ");
                put_hex(first);
                put("-");
                put_hex(msg - 1);
                put("=");
                put_hex(held_error);
            }
            first = msg;
            held_error = error;
        }
    }
    sweeping = FALSE;
    put("\r\n");
}

static void fields(const WNDCLASSW *got, const WNDCLASSW *asked, const WCHAR *name) {
    put("fields: style ");
    put_hex(got->style);
    put(got->proc == asked->proc ? " proc" : " other-proc");
    put(" extra ");
    put_hex((DWORD)got->class_extra);
    put(" ");
    put_hex((DWORD)got->window_extra);
    put(got->instance == asked->instance ? " instance" : " other-instance");
    put(got->icon == NULL ? " no-icon" : " icon");
    put(got->cursor == asked->cursor ? " cursor" : " other-cursor");
    put(" background ");
    put_hex((DWORD)got->background);
    put(got->menu_name == NULL ? " no-menu" : " menu");
    put(got->class_name == name ? " same-name" : " other-name");
    put("\r\n");
}

void entry(void) {
    static const WCHAR asked_name[] = L"SAKEWCLASS";
    WNDCLASSW wc = {0};
    WNDCLASSW got = {0};
    WNDCLASSA narrow = {0};
    HWND window;
    ATOM atom;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wideclass: start\r\n");
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 4;
    wc.window_extra = 8;
    wc.instance = GetModuleHandleW(NULL);
    wc.background = (HBRUSH)6;
    wc.class_name = L"SakeWClass";

    call("register");
    atom = RegisterClassW(&wc);
    answered(atom != 0);
    call("register.again");
    answered(RegisterClassW(&wc));

    call("info");
    answered(GetClassInfoW(wc.instance, asked_name, &got) == atom);
    fields(&got, &wc, asked_name);

    window = CreateWindowExW(0, L"SakeWClass", L"w", 0x80000000u, 0, 0, 40, 30, NULL, NULL, wc.instance, NULL);
    call("call.app");
    answered((DWORD)CallWindowProcW(proc, window, WM_APP, 1, 2));
    call("call.text");
    answered((DWORD)CallWindowProcW(proc, window, 0x000Cu, 0, (LPARAM)L"xyz"));
    call("call.length");
    answered((DWORD)CallWindowProcW(proc, window, 0x000Eu, 0, 0));
    call("notify.app");
    answered((DWORD)SendNotifyMessageW(window, WM_APP + 1, 3, 4));
    call("notify.text");
    answered((DWORD)SendNotifyMessageW(window, 0x000Cu, 0, (LPARAM)L"ab"));
    call("notify.length");
    answered((DWORD)SendNotifyMessageW(window, 0x000Eu, 0, 0));
    sweep("sweep.w", SendNotifyMessageW, window);
    narrow.proc = proc_a;
    narrow.instance = wc.instance;
    narrow.class_name = "SakeNarrowClass";
    RegisterClassA(&narrow);
    window = CreateWindowExA(0, "SakeNarrowClass", "a", 0x80000000u, 0, 0, 40, 30, NULL, NULL, wc.instance, NULL);
    sweep("sweep.a", SendNotifyMessageA, window);
    put("wideclass: end\r\n");
    ExitProcess(42);
}
