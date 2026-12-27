/*
 * ゲストのクラスの子ウィンドウを CreateWindowExW で作り、文字とクラスの名前を W で読み、親と一緒に壊す縦断シナリオ (user32 の
 * CreateWindowExW・DefWindowProcW・GetWindowTextW・SetWindowTextW・GetClassNameW・IsWindowUnicode・GetParent・GetDlgCtrlID・
 * DestroyWindow)。Notepad++ の編集欄 (クラス Scintilla、様式 0x42302000) と同じ形の子を含む。
 *
 * 届くメッセージの書き方は guest/proclog.h。子の手続きに届くものは前の行の child で分ける。
 */
#include "proclog.h"

IMPORT HINSTANCE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI IsWindow(HWND hwnd);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT void *WINAPI GetStockObject(int object);

#define WS_PARENT 0x02CF0000u
#define WS_SCINTILLA 0x42302000u
#define GWL_STYLE (-16)
#define BLACK_BRUSH 4

static LRESULT CALLBACK child_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    indent();
    put("child\r\n");
    return proc(hwnd, msg, wparam, lparam);
}

static void step(const char *name) {
    put(name);
    put("\r\n");
    depth++;
    SetLastError(MARK);
}

static void done(const char *name, DWORD value) {
    DWORD error = GetLastError();
    depth--;
    put_value(name, value);
    put_value(" error", error);
    put("\r\n");
}

static void describe(HWND window, HWND parent) {
    WCHAR text[64];
    RECT got;
    RECT base;
    put_value("window", (DWORD)IsWindow(window));
    put_value(" parent", GetParent(window) == parent);
    put_value(" id", (DWORD)GetDlgCtrlID(window));
    put_value(" style", (DWORD)GetWindowLongW(window, GWL_STYLE));
    put_value(" unicode", (DWORD)IsWindowUnicode(window));
    put_value(" visible", (DWORD)IsWindowVisible(window));
    GetWindowRect(window, &got);
    GetWindowRect(parent, &base);
    put_value(" left", (DWORD)(got.left - base.left));
    put_value(" top", (DWORD)(got.top - base.top));
    put_value(" width", (DWORD)(got.right - got.left));
    put_value(" height", (DWORD)(got.bottom - got.top));
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put("\r\n");
    text[0] = 0;
    SetLastError(MARK);
    put_value("text", (DWORD)GetWindowTextW(window, text, 64));
    put_value(" error", GetLastError());
    put_wide(" units", text);
    put("\r\n");
    text[0] = 0;
    SetLastError(MARK);
    put_value("class_name", (DWORD)GetClassNameW(window, text, 64));
    put_value(" error", GetLastError());
    put_wide(" units", text);
    put("\r\n");
}

static ATOM register_class(LPCWSTR name, WNDPROC handler) {
    WNDCLASSEXW wc;
    wc.size = sizeof(wc);
    wc.style = 0;
    wc.proc = handler;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleW(NULL);
    wc.icon = NULL;
    wc.cursor = LoadCursorW(NULL, (LPCWSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = name;
    wc.icon_small = NULL;
    return RegisterClassExW(&wc);
}

static HWND create(const char *name, LPCWSTR class_name, LPCWSTR title, DWORD style, int x, int y, int cx, int cy,
                   HWND parent, DWORD id, DWORD param) {
    HWND window;
    step(name);
    window = CreateWindowExW(0, class_name, title, style, x, y, cx, cy, parent, (HMENU)id, GetModuleHandleW(NULL),
                             (LPVOID)param);
    done(name, window != NULL);
    return window;
}

static HWND early;
static HWND late;

/* 作成の途中の重なるウィンドウに子を作る (Notepad++ の主ウィンドウと同じ)。 */
static LRESULT CALLBACK busy_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_NCCREATE) {
        early = create("early", L"SakeScintilla", L"early", WS_SCINTILLA, 3, 4, 50, 20, hwnd, 7, 0);
        describe(early, hwnd);
    }
    if (msg == WM_CREATE) {
        late = create("late", L"SakeScintilla", L"late", 0x50000000u, 5, 6, 70, 30, hwnd, 8, 0);
        describe(late, hwnd);
    }
    return proc(hwnd, msg, wparam, lparam);
}

void entry(void) {
    HWND parent;
    HWND editor;
    HWND shown;
    ATOM atom;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childwinw: start\r\n");
    register_class(L"SakeWideParent", proc);
    atom = register_class(L"SakeScintilla", child_proc);
    parent = CreateWindowExW(0, L"SakeWideParent", L"parent", WS_PARENT, 100, 60, 640, 480, NULL, NULL,
                             GetModuleHandleW(NULL), NULL);
    put_value("parent", parent != NULL);
    put("\r\n");
    editor = create("editor", L"SakeScintilla", L"", WS_SCINTILLA, 0, 0, 100, 50, parent, 0, 0);
    describe(editor, parent);
    shown = create("shown", (LPCWSTR)(DWORD)atom, L"\x3055\x3051 child", 0x50000000u, 10, 20, 100, 50, parent, 0x12345, 0x55);
    describe(shown, parent);
    step("settext");
    done("settext", (DWORD)SetWindowTextW(shown, L"\x65B0\x3057\x3044"));
    describe(shown, parent);
    create("missing", L"SakeNoSuchClass", L"", WS_SCINTILLA, 0, 0, 10, 10, parent, 1, 0);
    describe(create("unnamed", L"SakeScintilla", NULL, WS_SCINTILLA, 1, 2, 30, 40, parent, 2, 0), parent);
    create("vbar", L"SakeScintilla", L"", 0x40200000u, 0, 0, 40, 40, parent, 3, 0);
    create("hbar", L"SakeScintilla", L"", 0x40100000u, 0, 0, 40, 40, parent, 4, 0);
    step("destroy");
    done("destroy", (DWORD)DestroyWindow(parent));
    put_value("alive editor", (DWORD)IsWindow(editor));
    put_value(" shown", (DWORD)IsWindow(shown));
    put("\r\n");
    register_class(L"SakeBusyParent", busy_proc);
    step("busy");
    parent = CreateWindowExW(0x10u, L"SakeBusyParent", L"busy", 0x06CF0000u, 100, 60, 640, 480, NULL, NULL,
                             GetModuleHandleW(NULL), NULL);
    done("busy", parent != NULL);
    describe(early, parent);
    describe(late, parent);
    step("destroy.busy");
    done("destroy.busy", (DWORD)DestroyWindow(parent));
    put("childwinw: end\r\n");
    ExitProcess(42);
}
