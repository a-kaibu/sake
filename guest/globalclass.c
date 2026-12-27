/*
 * CS_GLOBALCLASS のクラス。別のモジュールの hInstance から引けるか・作れるか、同じ名前をもう一度登録できるか、どの登録が
 * 選ばれるか、別の hInstance で UnregisterClass できるかを書く。別のモジュールには kernel32 と user32 のハンドルを使う。
 * どのモジュールでもない番地 (third) も hInstance に使う。同じモジュールに同じ名前の global と local の両方があるときの
 * 選び方と消す順も書く。番地とアトムの値は書かない (等しいかだけを書く)。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *info);
IMPORT BOOL WINAPI UnregisterClassA(LPCSTR name, HINSTANCE instance);
IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);

#define CS_GLOBALCLASS 0x4000u
#define MARK 1234u
#define GCL_STYLE (-26)
#define GCL_HMODULE (-16)

static HINSTANCE module, other, third;

static ATOM register_class(const char *name, UINT style, HINSTANCE instance, int extra) {
    WNDCLASSA wc = {0};
    wc.style = style;
    wc.proc = DefWindowProcA;
    wc.window_extra = extra;
    wc.instance = instance;
    wc.class_name = name;
    SetLastError(MARK);
    return RegisterClassA(&wc);
}

static void registered(const char *step, ATOM atom) {
    DWORD error = GetLastError();
    put(step);
    line(" ok", atom != 0);
    line(" error", error);
}

static void looked(const char *step, const char *name, HINSTANCE instance) {
    WNDCLASSA wc;
    SetLastError(MARK);
    BOOL ok = GetClassInfoA(instance, name, &wc);
    DWORD error = GetLastError();
    put(step);
    line(" ok", ok != 0);
    line(" error", error);
    if (ok) {
        line(" style", wc.style);
        line(" extra", (DWORD)wc.window_extra);
        line(" own", wc.instance == module);
        line(" other", wc.instance == other);
        line(" given", wc.instance == instance);
    }
}

static void made(const char *step, const char *name, HINSTANCE instance) {
    SetLastError(MARK);
    HWND window = CreateWindowExA(0, name, NULL, 0, 0, 0, 10, 10, NULL, NULL, instance, NULL);
    DWORD error = GetLastError();
    put(step);
    line(" ok", window != NULL);
    line(" error", error);
    if (window != NULL) {
        line(" style", GetClassLongA(window, GCL_STYLE));
        line(" extra_bytes", GetClassLongA(window, -18));
        line(" module_own", (HINSTANCE)GetClassLongA(window, GCL_HMODULE) == module);
        line(" module_other", (HINSTANCE)GetClassLongA(window, GCL_HMODULE) == other);
        DestroyWindow(window);
    }
}

static void removed(const char *step, const char *name, HINSTANCE instance) {
    SetLastError(MARK);
    BOOL ok = UnregisterClassA(name, instance);
    DWORD error = GetLastError();
    put(step);
    line(" ok", ok != 0);
    line(" error", error);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    module = GetModuleHandleA(NULL);
    other = GetModuleHandleA("kernel32.dll");
    third = (HINSTANCE)0x12340000u;

    registered("global.register", register_class("SakeGlobal", CS_GLOBALCLASS | 3u, module, 4));
    looked("global.own", "SakeGlobal", module);
    looked("global.other", "SakeGlobal", other);
    looked("global.null", "SakeGlobal", NULL);
    made("global.create_own", "SakeGlobal", module);
    made("global.create_other", "SakeGlobal", other);
    made("global.create_null", "SakeGlobal", NULL);
    registered("global.again_own", register_class("SakeGlobal", CS_GLOBALCLASS, module, 0));
    registered("global.again_other", register_class("sakeglobal", CS_GLOBALCLASS, other, 8));
    registered("global.local_own", register_class("SakeGlobal", 0, module, 0));
    registered("global.local_third", register_class("SakeGlobal", 0, third, 12));
    made("global.create_third", "SakeGlobal", third);
    made("global.create_other2", "SakeGlobal", other);
    looked("global.third", "SakeGlobal", third);

    registered("local.register", register_class("SakeLocal", 0, module, 0));
    looked("local.other", "SakeLocal", other);
    made("local.create_other", "SakeLocal", other);
    registered("local.global_other", register_class("SakeLocal", CS_GLOBALCLASS, other, 16));
    made("local.create_own", "SakeLocal", module);
    made("local.create_third", "SakeLocal", third);

    removed("global.remove_third_local", "SakeGlobal", third);
    removed("global.remove_third_global", "SakeGlobal", third);
    removed("global.remove_other", "SakeGlobal", other);
    removed("global.remove_own", "SakeGlobal", module);
    removed("local.remove_other", "SakeLocal", other);
    removed("local.remove_other_again", "SakeLocal", other);

    registered("both.local_first", register_class("SakeBoth", 0, module, 4));
    registered("both.global_second", register_class("SakeBoth", CS_GLOBALCLASS, module, 8));
    made("both.create_own", "SakeBoth", module);
    made("both.create_other", "SakeBoth", other);
    looked("both.own", "SakeBoth", module);
    removed("both.remove_own", "SakeBoth", module);
    made("both.create_own_after", "SakeBoth", module);
    removed("both.remove_own_again", "SakeBoth", module);
    made("both.create_own_last", "SakeBoth", module);

    registered("order.global_first", register_class("SakeOrder", CS_GLOBALCLASS, module, 8));
    registered("order.local_second", register_class("SakeOrder", 0, module, 4));
    made("order.create_own", "SakeOrder", module);
    looked("order.own", "SakeOrder", module);
    removed("order.remove_own", "SakeOrder", module);
    made("order.create_own_after", "SakeOrder", module);
    removed("order.remove_own_again", "SakeOrder", module);

    {
        ATOM global = register_class("SakeAtom", CS_GLOBALCLASS, module, 4);
        registered("atom.register", global);
        looked("atom.own", (const char *)(DWORD)global, module);
        looked("atom.other", (const char *)(DWORD)global, other);
        made("atom.create_other", (const char *)(DWORD)global, other);
        removed("atom.remove_other", (const char *)(DWORD)global, other);
        removed("atom.remove_own_again", (const char *)(DWORD)global, module);
    }

    put("globalclass: end\r\n");
    ExitProcess(42);
}
