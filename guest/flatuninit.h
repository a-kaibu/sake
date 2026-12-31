/*
 * comctl32 の UninitializeFlatSB を問う。スクロールバーの様式の無い隠れたウィンドウへ、InitializeFlatSB の前と後、手続きを
 * アプリがさらに差し替えた後に呼び、答え・最後のエラー (前に 1234)・届いたメッセージ・手続き (初めのもの 1、アプリが後から
 * 差し替えたもの 2、その他 3)・様式・FlatSB_SetScrollProp の答えを書く。guest/flatuninit.c は版 5.82、guest/flatuninit6.c は
 * 版 6 の manifest を持つ。
 */
#include "out.h"
#include "user.h"

/* ウィンドウの手続きの番地は番地の幅。 */
typedef __INTPTR_TYPE__ ADDRESS;
#ifdef _WIN64
IMPORT ADDRESS WINAPI GetWindowLongPtrA(HWND hwnd, int index);
IMPORT ADDRESS WINAPI SetWindowLongPtrA(HWND hwnd, int index, ADDRESS value);
#define GET_PROC(window) GetWindowLongPtrA(window, -4)
#define SET_PROC(window, value) SetWindowLongPtrA(window, -4, (ADDRESS)(value))
#else
#define GET_PROC(window) ((ADDRESS)GetWindowLongA(window, -4))
#define SET_PROC(window, value) ((ADDRESS)SetWindowLongA(window, -4, (LONG)(value)))
#endif

IMPORT BOOL WINAPI InitializeFlatSB(HWND hwnd);
IMPORT LONG WINAPI UninitializeFlatSB(HWND hwnd);
IMPORT BOOL WINAPI FlatSB_SetScrollProp(HWND hwnd, UINT index, int value, BOOL redraw);
#ifndef _WIN64
IMPORT LRESULT WINAPI CallWindowProcA(void *proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
#endif

#define MARK 1234u
#define GWL_WNDPROC (-4)
#define GWL_STYLE (-16)

static const char CLASS_NAME[] = "SakeUninit";
static int logging;
static ADDRESS initial;
#ifndef _WIN64
static void *before_app;
#endif

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void message(const char *who, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg < 0xC000u) {
        put("  ");
        put(who);
        put_value(" msg", msg);
        put_value(" wparam", wparam);
        /* WINDOWPOS の旗、STYLESTRUCT の前と後の様式 */
        if (msg == 0x46u || msg == 0x47u) {
            put_value(" flags", ((const DWORD *)lparam)[6]);
        } else if (msg == 0x7Cu || msg == 0x7Du) {
            put_value(" old", ((const DWORD *)lparam)[0]);
            put_value(" new", ((const DWORD *)lparam)[1]);
        }
        put("\r\n");
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    message("class", msg, wparam, lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

#ifndef _WIN64
static LRESULT CALLBACK app(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    message("app", msg, wparam, lparam);
    return CallWindowProcA(before_app, hwnd, msg, wparam, lparam);
}
#endif

static HWND form;

static void state(void) {
    ADDRESS now = GET_PROC(form);
#ifdef _WIN64
    put_value("  proc", now == initial ? 1 : 3);
#else
    put_value("  proc", now == initial ? 1 : now == (ADDRESS)app ? 2 : 3);
#endif
    put_value(" style", (DWORD)GetWindowLongA(form, GWL_STYLE));
    put("\r\n");
}

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    logging = 0;
    put(name);
    put_value("", value);
    put_value(" error", error);
    put("\r\n");
}

static void begin(void) {
    logging = 1;
    SetLastError(MARK);
}

static void uninitialize(const char *name, HWND hwnd) {
    begin();
    answer(name, (DWORD)UninitializeFlatSB(hwnd));
    state();
}

static void initialize(const char *name) {
    begin();
    answer(name, (DWORD)InitializeFlatSB(form));
    state();
}

static void prop(const char *name) {
    begin();
    answer(name, (DWORD)FlatSB_SetScrollProp(form, 0x100, 0, FALSE));
}

static void create(void) {
    form = CreateWindowExA(0, CLASS_NAME, "form", 0x06CA0000u, 10, 10, 200, 150, NULL, NULL, GetModuleHandleA(NULL), NULL);
    initial = GET_PROC(form);
    line("form", form != NULL);
}

static void run(void) {
    WNDCLASSA wc = {0, proc, 0, 0, NULL, NULL, NULL, NULL, NULL, CLASS_NAME};
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    create();
    begin();
    answer("null", (DWORD)UninitializeFlatSB(NULL));
    uninitialize("never", form);
    initialize("initialize");
    uninitialize("after", form);
    uninitialize("twice", form);
    prop("prop.after");
    initialize("initialize.again");
    prop("prop.again");
    DestroyWindow(form);

#ifndef _WIN64
    create();
    initialize("initialize");
    before_app = (void *)SET_PROC(form, app);
    uninitialize("under.app", form);
    prop("under.app.prop");
    begin();
    answer("send", (DWORD)SendMessageA(form, 0x400, 7, 0));
    uninitialize("under.app.twice", form);
    initialize("under.app.initialize");
    uninitialize("under.app.uninitialize", form);
    DestroyWindow(form);
#endif
    begin();
    answer("destroyed", (DWORD)UninitializeFlatSB(form));
}
