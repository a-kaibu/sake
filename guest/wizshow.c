/*
 * 前面でない活性の見えるポップアップ (大きさ 0) を持つプロセスが、その下の隠れたウィンドウの下に隠れたフォームを作り、子を見せてから
 * フォームを見せて前へ出す縦断シナリオ (user32 の SetActiveWindow・ShowWindow・SetWindowPos・WindowFromPoint)。体験版 c02c の Inno Setup の
 * 子 trial.tmp の順: TApplication の見えるポップアップ (0x94CA0000)、その下の隠れた TMainForm (0x06CF0000)、その下の TWizardForm
 * (0x06CA0000) と入れ子のページ。SetActiveWindow(TApplication) の後で、ページを SWP_SHOWWINDOW で、フォームを ShowWindow(SW_SHOWNORMAL) で
 * 見せ、SetWindowPos(HWND_TOP, 3) で前へ出して、メッセージを取り出す。
 */
#include "winlog.h"

IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HWND WINAPI SetActiveWindow(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetForegroundWindow(void);

static HINSTANCE module;

static HWND window(const char *name, int slot, const char *class_name, DWORD style, int x, int y, int cx, int cy, HWND parent) {
    HWND made;
    call_begin(name);
    name_next(slot, name);
    made = CreateWindowExA(0, class_name, name, style, x, y, cx, cy, parent, NULL, module, NULL);
    call_end(name, made != NULL);
    return made;
}

static void state(const char *name) {
    HWND front = GetForegroundWindow();
    put(name);
    put_window(" active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put_value(" front", is_watched(front));
    put("\r\n");
}

static void activate(const char *name, HWND hwnd) {
    HWND before;
    call_begin(name);
    before = SetActiveWindow(hwnd);
    call_end(name, before != NULL);
    put_window("before", before);
    put("\r\n");
    state(name);
}

static void place(const char *name, HWND hwnd, HWND after, UINT flags) {
    BOOL done;
    call_begin(name);
    done = SetWindowPos(hwnd, after, 0, 0, 0, 0, flags);
    call_end(name, (DWORD)done);
}

/* log_proc の書かない WM_IME_NOTIFY も書く手続き (フォーカスの移りで、どのウィンドウの IME の状態の窓が開き閉じするか)。 */
static LRESULT CALLBACK wizard_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg == 0x0282u) {
        indent();
        put_window("notify", hwnd);
        put_value(" wparam", wparam);
        put("\r\n");
    }
    return naming_proc(hwnd, msg, wparam, lparam);
}

static void add(const char *name, HBRUSH brush) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = wizard_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = brush;
    wc.menu_name = NULL;
    wc.class_name = name;
    put_value(name, RegisterClassA(&wc) != 0);
    put("\r\n");
}

void entry(void) {
    HWND app;
    HWND main_form;
    HWND form;
    HWND page;
    HWND inner;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wizshow: start\r\n");
    module = GetModuleHandleA(NULL);
    add("SakeApp", NULL);
    add("SakeForm", (HBRUSH)16);
    logging = 1;
    app = window("app", 0, "SakeApp", 0x94CA0000u, 512, 384, 0, 0, NULL);
    /* 見えるウィンドウを他のプロセスが見に来る間は、最後のエラーを書かない。 */
    watched_by_others = 1;
    drain();
    watched_by_others = 0;
    state("shown");
    main_form = window("main", 1, "SakeForm", 0x06CF0000u, 1, 95, 320, 240, app);
    form = window("form", 2, "SakeForm", 0x06CA0000u, 214, 174, 596, 371, main_form);
    page = window("page", 3, "SakeForm", 0x46000000u, 0, 0, 580, 289, form);
    activate("active.app", app);
    inner = window("inner", 4, "SakeForm", 0x46000000u, 47, 66, 487, 189, page);
    place("reveal.inner", inner, NULL, 0x57u);
    place("reveal.page", page, NULL, 0x57u);
    call_begin("show");
    call_end("show", (DWORD)ShowWindow(form, 1));
    state("show");
    place("top", form, NULL, 3u);
    state("top");
    watched_by_others = 1;
    drain();
    watched_by_others = 0;
    state("drained");
    place("top.again", form, NULL, 3u);
    place("top.quiet", form, NULL, 0x13u);
    put_family("form", form);
    put_family("page", page);
    activate("active.app.again", app);
    activate("active.form", form);
    place("top.app", app, NULL, 3u);
    place("top.last", form, NULL, 3u);
    watched_by_others = 1;
    drain();
    watched_by_others = 0;
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    state("destroyed");
    watched_by_others = 1;
    drain();
    watched_by_others = 0;
    call_begin("destroy.app");
    call_end("destroy.app", (DWORD)DestroyWindow(app));
    drain();
    put("wizshow: end\r\n");
    ExitProcess(42);
}
