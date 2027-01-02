/*
 * 子のウィンドウを持ち主にして作るウィンドウを問う縦断シナリオ。Win16 の Castle of the Winds は、町の話の窓を、地図の欄 (子) を持ち主に
 * した WS_POPUP で作る。
 *
 * 見える持ち主のウィンドウと、その子と孫を作り、子か孫を持ち主にしてウィンドウを作る。作る間に届くメッセージ (guest/winlog.h) と、できた
 * ウィンドウの持ち主・親・活性・フォーカス・持ち主の順、持ち主の子を壊した後と持ち主の本体を壊した後を書く。本体にメニューがある場合は、文書に無いメニューの描画のメッセージが回ごとに変わるので、状態だけを書く。
 */
#include "winlog.h"

IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT BOOL WINAPI IsWindow(HWND hwnd);
IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT HWND WINAPI GetLastActivePopup(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

typedef struct {
    DWORD type;
    unsigned short vk;
    unsigned short scan;
    DWORD flags;
    DWORD time;
    DWORD extra;
    DWORD union_rest[2];
} KEY_INPUT;

IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);

/* このプロセスが最後の入力を受けたことにする (Shift の押しと離し)。 */
static void take_last_input(void) {
    static KEY_INPUT inputs[2];
    inputs[0].type = 1;
    inputs[0].vk = 0x10;
    inputs[1].type = 1;
    inputs[1].vk = 0x10;
    inputs[1].flags = 2;
    SendInput(2, inputs, sizeof(KEY_INPUT));
}

static HWND top;
static HWND child;
static HWND grand;
static HWND popup;
static HWND lone;

static void state(const char *label) {
    put(label);
    put_window(" focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put_window(" last_popup", GetLastActivePopup(top));
    put_value(" popup", (DWORD)IsWindow(popup));
    if (IsWindow(popup)) {
        put_window(" owner", GetWindow(popup, GW_OWNER));
        put_window(" parent", GetParent(popup));
        put_window(" hwnd_parent", (HWND)(__SIZE_TYPE__)GetWindowLongA(popup, GWL_HWNDPARENT));
        put_value(" visible", (DWORD)IsWindowVisible(popup));
    }
    put_value(" top_enabled", (DWORD)IsWindowEnabled(top));
    put("\r\n");
}

static void make(const char *label, DWORD style, HWND owner) {
    DWORD error;
    watch(3, NULL, "popup");
    name_next(3, "popup");
    call_begin(label);
    popup = CreateWindowExA(0, "SakeChildOwner", "popup", style, 60, 60, 200, 120, owner, NULL, GetModuleHandleA(NULL), NULL);
    error = GetLastError();
    call_end(label, popup != NULL);
    put_value("error", error);
    put("\r\n");
    watch(3, popup, "popup");
    drain();
}

static void drop(const char *label, HWND hwnd) {
    call_begin(label);
    call_end(label, DestroyWindow(hwnd));
    drain();
}

static void family(HINSTANCE module) {
    child = CreateWindowExA(0, "SakeChildOwner", "child", 0x56000000u, 10, 10, 200, 150, top, (HMENU)1, module, NULL);
    watch(1, child, "child");
    grand = CreateWindowExA(0, "SakeChildOwner", "grand", 0x56000000u, 5, 5, 60, 40, child, (HMENU)2, module, NULL);
    watch(2, grand, "grand");
    SetFocus(child);
    drain();
}

static void scene(const char *name, DWORD style, HWND *owner, int messages) {
    put(name);
    put("\r\n");
    logging = messages;
    make("create", style, *owner);
    state("after");
    drop("destroy", popup);
    logging = 0;
    state("gone");
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    on_screen = 1;
    put("childowner: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeChildOwner";
    RegisterClassA(&wc);
    take_last_input();
    top = CreateWindowExA(0, "SakeChildOwner", "top", 0x00CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    watch(0, top, "top");
    ShowWindow(top, 5);
    SetForegroundWindow(top);
    family(module);
    scene("popup.child", 0x92400000u, &child, 1);
    SetFocus(child);
    drain();
    scene("popup.grand", 0x92400000u, &grand, 1);
    SetFocus(child);
    drain();
    scene("hidden_popup.child", 0x82400000u, &child, 1);
    lone = CreateWindowExA(0, "SakeChildOwner", "lone", 0x46000000u, 220, 10, 60, 60, top, (HMENU)3, module, NULL);
    watch(4, lone, "lone");
    scene("popup.hidden_child", 0x92400000u, &lone, 1);
    ShowWindow(lone, 5);
    drain();
    EnableWindow(lone, FALSE);
    drain();
    scene("popup.disabled_child", 0x92400000u, &lone, 1);
    SetFocus(child);
    drain();
    /* 持ち主の本体が最大化しているとき (Castle of the Winds は本体を最大化して遊ぶ)。後は、本体を無効にして開き、有効に戻してから壊す形。 */
    ShowWindow(top, 3);
    drain();
    SetFocus(child);
    drain();
    scene("popup.maximized", 0x92400000u, &child, 1);
    SetFocus(child);
    drain();
    put("modal.maximized\r\n");
    logging = 1;
    EnableWindow(top, FALSE);
    make("create", 0x92400000u, child);
    EnableWindow(top, TRUE);
    state("after");
    drop("destroy", popup);
    logging = 0;
    state("gone");
    ShowWindow(top, 9);
    drain();
    SetFocus(child);
    drain();
    /* 持ち主の本体にメニューがあるとき (Castle of the Winds の本体の窓)。 */
    {
        HMENU menu = CreateMenu();
        AppendMenuA(menu, 0, 100, "File");
        SetMenu(top, menu);
        drain();
    }
    scene("popup.menu", 0x92400000u, &child, 0);
    SetFocus(child);
    drain();
    put("destroy_child\r\n");
    make("create", 0x92400000u, grand);
    drop("destroy.child", child);
    state("orphan");
    drop("destroy.popup", popup);
    family(module);
    make("create", 0x92400000u, grand);
    drop("destroy.top", top);
    state("closed");
    put("childowner: end\r\n");
    ExitProcess(42);
}
