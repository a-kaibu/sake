/*
 * 既定の押しボタン (BS_DEFPUSHBUTTON) の無いモーダルのダイアログの DM_GETDEFID の答えと、見せるまでのメッセージを問うゲスト
 * (user32。Castle of the Winds)。
 *
 * 押しボタンは既定でない番号 5 の一つだけ。WM_INITDIALOG と表示の後の WM_TIMER で DM_GETDEFID の答えと最後のエラーを書き、WM_TIMER で
 * EndDialog する前に DM_SETDEFID で番号 0 にしてもう一度問う。
 *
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

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
typedef unsigned short WORD;

IMPORT LRESULT WINAPI DialogBoxIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI CreateDialogIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT UINT_PTR WINAPI SetTimer(HWND hwnd, UINT_PTR id, UINT elapse, TIMERPROC proc);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);

#define WM_INITDIALOG 0x0110u
#define WM_TIMER_ 0x0113u

/* 持ち主つきの DS_SETFONT・DS_MODALFRAME の箱 (WS_POPUP・WS_CAPTION・WS_SYSMENU) に、押しボタン一つ。 */
static __declspec(align(4)) WORD built[64];

/* 項目の前を 4 バイトの境界にそろえる。 */
static void build(void) {
    static const WORD head[] = {0x00c0, 0x80c8, 0, 0, 1, 10, 10, 120, 60, 0, 0, 'B', 'o', 'x', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0};
    static const WORD item[] = {0x0000, 0x5001, 0, 0, 40, 30, 40, 14, 5, 0xffff, 0x0080, 'O', 'K', 0, 0};
    int at = 0, i;
    for (i = 0; i < (int)(sizeof head / sizeof head[0]); i++) {
        built[at++] = head[i];
    }
    if (at & 1) {
        built[at++] = 0;
    }
    for (i = 0; i < (int)(sizeof item / sizeof item[0]); i++) {
        built[at++] = item[i];
    }
}

/* WM_GETICON は他のプロセス (シェル) も送り、実機の回ごとに数が変わるので書かない。 */
#define SKIPPED(msg) ((msg) == 0x007Fu)

/* 引数がハンドルのメッセージ (WM_SETFONT・WM_INITDIALOG・WM_CTLCOLOR*・WM_ENTERIDLE) は、値は実行ごとに変わるので、0 でないかと窓の名前を書く。 */
static int handles(UINT msg) {
    return msg == 0x0030u || msg == WM_INITDIALOG || msg == 0x0121u || msg == 0x0135u || msg == 0x0136u;
}

static void enter_window(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (!handles(msg)) {
        enter(hwnd, msg, wparam, lparam);
        return;
    }
    indent();
    put_window("proc", hwnd);
    put_value(" msg", msg);
    put_value(" handle", wparam != 0);
    put_window(" window", (HWND)lparam);
    put("\r\n");
    depth++;
}

static LRESULT CALLBACK owner_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    name_first(hwnd);
    /* WM_ENTERIDLE は輪が待つたびに来て、回数は実行ごとに変わりうるので、初めの一つだけ書く。 */
    static int idled;
    if (unlogged(msg, lparam) || SKIPPED(msg) || (msg == 0x0121u && idled++)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    enter_window(hwnd, msg, wparam, lparam);
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    leave(hwnd, msg, lparam, result);
    return result;
}

static void asked(HWND hwnd) {
    LRESULT answer;
    SetLastError(1234);
    answer = SendMessageA(hwnd, 0x0400u, 0, 0);
    put_value("defid", (DWORD)answer);
    put_value(" error", GetLastError());
    put("\r\n");
}

/* 2 段目 (モードレス) の間。作成の後の WM_WINDOWPOSCHANGED は、実機で届く回と届かない回があるので書かない。 */
static int second_phase;

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result = FALSE;
    int logged;
    name_first(hwnd);
    logged = !unlogged(msg, lparam) && !SKIPPED(msg) && !(second_phase && msg == 0x0047u);
    if (logged) {
        enter_window(hwnd, msg, wparam, lparam);
    }
    if (msg == WM_INITDIALOG) {
        asked(hwnd);
        SetTimer(hwnd, 1, 200, NULL);
        result = TRUE;
    }
    if (msg == WM_TIMER_) {
        asked(hwnd);
        /* DM_SETDEFID で番号 0 にした後の答え。 */
        SendMessageA(hwnd, 0x0401u, 0, 0);
        asked(hwnd);
        EndDialog(hwnd, 7);
        result = TRUE;
    }
    if (logged) {
        leave(hwnd, msg, lparam, result);
    }
    return result;
}

void entry(void) {
    static WNDCLASSA wc;
    HWND owner;
    LRESULT result;
    HWND modeless;
    wc.proc = owner_proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDlgNoDef";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    on_screen = 1;
    watched_by_others = 1;
    put("dlgnodef: start\r\n");
    build();
    RegisterClassA(&wc);
    take_last_input();
    name_next(0, "owner");
    owner = CreateWindowExA(0, "SakeDlgNoDef", "owner", 0x00cf0000u, 100, 50, 300, 200, NULL, NULL, wc.instance, NULL);
    ShowWindow(owner, 5);
    SetForegroundWindow(owner);
    drain();
    logging = 1;
    name_next(1, "dialog");
    result = DialogBoxIndirectParamA(wc.instance, built, owner, dialog_proc, 0);
    put_value("result", (DWORD)result);
    put_window(" active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put_value(" enabled", (DWORD)IsWindowEnabled(owner));
    put("\r\n");
    drain();
    /* 見えるウィンドウを無くしてから、持ち主の無い隠れたモードレスのダイアログ (タイマーは掛けても回る前に壊す)。 */
    logging = 0;
    DestroyWindow(owner);
    drain();
    logging = 1;
    second_phase = 1;
    name_next(2, "modeless");
    modeless = CreateDialogIndirectParamA(wc.instance, built, NULL, dialog_proc, 0);
    asked(modeless);
    drain();
    logging = 0;
    DestroyWindow(modeless);
    put("dlgnodef: end\r\n");
    ExitProcess(42);
}
