/*
 * comctl32 の UninitializeFlatSB を問う。隠れた WS_VSCROLL | WS_HSCROLL のウィンドウへ、InitializeFlatSB の前、後、範囲を
 * 置いた後、手続きをアプリがさらに差し替えた後に呼び、答え・最後のエラー (前に 1234)・届いたメッセージ・手続き
 * (初めのもの 1、アプリが後から差し替えたもの 2、その他 3)・様式・GetScrollInfo の答えを書く。guest/flatuninit.c は版 5.82、
 * guest/flatuninit6.c は版 6 の manifest を持つ。
 */
#include "out.h"
#include "user.h"

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} SCROLLINFO;

IMPORT BOOL WINAPI InitializeFlatSB(HWND hwnd);
IMPORT LONG WINAPI UninitializeFlatSB(HWND hwnd);
IMPORT BOOL WINAPI FlatSB_SetScrollProp(HWND hwnd, UINT index, int value, BOOL redraw);
IMPORT int WINAPI FlatSB_SetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info, BOOL redraw);
IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info);
IMPORT LRESULT WINAPI CallWindowProcA(void *proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define MARK 1234u
#define GWL_WNDPROC (-4)
#define GWL_STYLE (-16)

static const char CLASS_NAME[] = "SakeUninit";
static int logging;
static LONG initial;
static void *before_app;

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

static LRESULT CALLBACK app(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    message("app", msg, wparam, lparam);
    return CallWindowProcA(before_app, hwnd, msg, wparam, lparam);
}

static HWND form;

static void state(void) {
    LONG now = GetWindowLongA(form, GWL_WNDPROC);
    SCROLLINFO info;
    DWORD *at = (DWORD *)&info;
    int bar;
    put_value("  proc", now == initial ? 1 : now == (LONG)app ? 2 : 3);
    put_value(" style", (DWORD)GetWindowLongA(form, GWL_STYLE));
    put("\r\n");
    for (bar = 0; bar < 2; bar++) {
        DWORD i;
        BOOL ok;
        for (i = 0; i < sizeof info / 4; i++) {
            at[i] = 0xEEEEEEEEu;
        }
        info.size = sizeof info;
        info.mask = 0x17;
        SetLastError(MARK);
        ok = GetScrollInfo(form, bar, &info);
        put_value(bar == 0 ? "  horizontal" : "  vertical", (DWORD)ok);
        put_value(" error", GetLastError());
        put_value(" min", (DWORD)info.min);
        put_value(" max", (DWORD)info.max);
        put_value(" page", info.page);
        put_value(" pos", (DWORD)info.pos);
        put("\r\n");
    }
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
}

static void initialize(const char *name) {
    begin();
    answer(name, (DWORD)InitializeFlatSB(form));
}

static void range(int bar) {
    SCROLLINFO info = {sizeof(SCROLLINFO), 0x17, 0, 100, 10, 5, 0};
    begin();
    answer("scroll", (DWORD)FlatSB_SetScrollInfo(form, bar, &info, TRUE));
}

static void create_styled(DWORD scroll) {
    form = CreateWindowExA(0, CLASS_NAME, "form", 0x00CF0000u | scroll, 10, 10, 200, 150, NULL, NULL, GetModuleHandleA(NULL), NULL);
    initial = GetWindowLongA(form, GWL_WNDPROC);
    line("form", form != NULL);
}

static void create(void) {
    create_styled(0x00300000u);
}

/* スクロールバーの様式 `scroll` のウィンドウで、初期化して解く。 */
static void styled(DWORD scroll) {
    create_styled(scroll);
    initialize("initialize");
    state();
    uninitialize("uninitialize", form);
    state();
    initialize("initialize.again");
    begin();
    answer("prop", (DWORD)FlatSB_SetScrollProp(form, 0x100, 0, FALSE));
    uninitialize("after.prop", form);
    state();
    DestroyWindow(form);
}

static void run(void) {
    WNDCLASSA wc = {0, proc, 0, 0, NULL, NULL, NULL, NULL, NULL, CLASS_NAME};
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    uninitialize("null", NULL);

    /* 初めの GetScrollInfo が使うモジュールの読み込みで変わる最後のエラーを、先に済ませる */
    create();
    {
        SCROLLINFO info = {sizeof(SCROLLINFO), 0x17, 0, 0, 0, 0, 0};
        GetScrollInfo(form, 0, &info);
    }
    DestroyWindow(form);

    create();
    uninitialize("never", form);
    state();
    initialize("initialize");
    state();
    uninitialize("after", form);
    state();
    uninitialize("twice", form);
    begin();
    answer("prop", (DWORD)FlatSB_SetScrollProp(form, 0x100, 0, FALSE));
    initialize("initialize.again");
    state();
    range(0);
    range(1);
    state();
    uninitialize("ranged", form);
    state();
    DestroyWindow(form);

    create();
    initialize("initialize");
    before_app = (void *)SetWindowLongA(form, GWL_WNDPROC, (LONG)app);
    state();
    uninitialize("under.app", form);
    state();
    begin();
    answer("send", (DWORD)SendMessageA(form, 0x400, 7, 0));
    uninitialize("under.app.twice", form);
    state();
    initialize("under.app.initialize");
    state();
    uninitialize("under.app.uninitialize", form);
    state();
    DestroyWindow(form);
    uninitialize("destroyed", form);

    styled(0);
    styled(0x00200000u);
}
