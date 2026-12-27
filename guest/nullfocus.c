/*
 * SetFocus(NULL) で前面の見えるウィンドウと子からフォーカスを外すゲスト (user32)。
 *
 * 呼び出しの間に届くメッセージ (guest/winlog.h) と、SetFocus の答え、最後のエラー、フォーカスと活性のウィンドウを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "winlog.h"

/* キーボードの INPUT (i686 の 28 バイト)。 */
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
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);

IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);

/* このプロセスが最後の入力を受けたことにする (Shift の押しと離し。Windows 実機はそうしないと SetForegroundWindow を拒む)。 */
static void take_last_input(void) {
    static KEY_INPUT inputs[2];
    inputs[0].type = 1;
    inputs[0].vk = 0x10;
    inputs[1].type = 1;
    inputs[1].vk = 0x10;
    inputs[1].flags = 2;
    SendInput(2, inputs, sizeof(KEY_INPUT));
}

static void focus(const char *call, HWND hwnd) {
    HWND before;
    call_begin(call);
    before = SetFocus(hwnd);
    call_end(call, before != NULL);
    put_window("before", before);
    put_window(" focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put("\r\n");
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND parent;
    HWND child;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("nullfocus: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeNullFocus";
    RegisterClassA(&wc);
    take_last_input();
    name_next(0, "parent");
    parent = CreateWindowExA(0, "SakeNullFocus", "SakeNullFocus", 0x00CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    ShowWindow(parent, 5);
    SetForegroundWindow(parent);
    name_next(1, "child");
    child = CreateWindowExA(0, "SakeNullFocus", NULL, 0x40000000u, 10, 20, 100, 50, parent, NULL, module, NULL);
    drain();
    on_screen = 1;
    logging = 1;
    focus("null.parent", NULL);
    focus("null.again", NULL);
    focus("back.parent", parent);
    focus("to.child", child);
    focus("null.child", NULL);
    focus("back.child", child);
    logging = 0;
    put("nullfocus: end\r\n");
    ExitProcess(42);
}
