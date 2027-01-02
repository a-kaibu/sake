/*
 * WM_CREATE の中で子を作る、見える WS_CLIPCHILDREN の持たれるポップアップを作る縦断シナリオ。Win16 の Castle of the Winds は、町の話の窓を
 * こうして作り、既定の押しボタンを置く。
 *
 * 見える持ち主のウィンドウの上に、ポップアップ (WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN | WS_DLGFRAME) を作る。作る間に届くメッセージ
 * (guest/winlog.h) と、フォーカス・活性を書く。子は既定の押しボタン (BUTTON) か、ゲストのクラス。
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
static HWND popup;
static HWND kid;

static void state(const char *label) {
    put(label);
    put_window(" focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put_value(" visible", (DWORD)IsWindowVisible(popup));
    put("\r\n");
}

static const char *kid_class;

static LRESULT CALLBACK popup_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    /* WM_CTLCOLORBTN の引数と答えは回ごとに変わるハンドルなので書かない。 */
    if (msg == 0x0135u) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    result = naming_proc(hwnd, msg, wparam, lparam);
    if (msg == WM_CREATE && GetWindow(hwnd, GW_OWNER) == top) {
        watch(2, NULL, "kid");
        name_next(2, "kid");
        kid = CreateWindowExA(0, kid_class, "OK", 0x50000001u, 20, 40, 80, 30, hwnd, (HMENU)1, GetModuleHandleA(NULL), NULL);
        watch(2, kid, "kid");
    }
    return result;
}

static void scene(const char *name, const char *class_name, HINSTANCE module) {
    put(name);
    put("\r\n");
    kid_class = class_name;
    watch(1, NULL, "popup");
    name_next(1, "popup");
    logging = 1;
    call_begin("create");
    popup = CreateWindowExA(0, "SakeShowKidsPopup", "popup", 0x92400000u, 60, 60, 240, 140, top, NULL, module, NULL);
    call_end("create", popup != NULL);
    state("created");
    drain();
    logging = 0;
    state("drained");
    DestroyWindow(popup);
    drain();
    SetFocus(top);
    drain();
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    on_screen = 1;
    put("showkids: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeShowKids";
    RegisterClassA(&wc);
    wc.proc = popup_proc;
    wc.class_name = "SakeShowKidsPopup";
    RegisterClassA(&wc);
    take_last_input();
    top = CreateWindowExA(0, "SakeShowKids", "top", 0x00CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    watch(0, top, "top");
    ShowWindow(top, 5);
    SetForegroundWindow(top);
    drain();
    scene("button", "BUTTON", module);
    scene("guest", "SakeShowKids", module);
    put("showkids: end\r\n");
    ExitProcess(42);
}
