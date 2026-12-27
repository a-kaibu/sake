/*
 * 見えるウィンドウの中の、フォーカスのある押しボタンを隠して見せるゲスト (7-Zip の 7zG.exe の展開の窓の「後ろで」のボタン)。
 * (user32 の SetFocus・ShowWindow)。後半は 7zG.exe と同じく見えるモーダルのダイアログの中で隠す。
 *
 * 枠の無いポップアップを見せ、その中に WS_VISIBLE のコントロールと隠れたコントロールを作り、隠し、見せ、壊す。親の手続きが受ける
 * メッセージを入れ子の深さをつけて全て書く (guest/winlog.h)。DC とブラシのハンドルは実行ごとに変わるので、色を問うメッセージは
 * コントロールの番号で書く。見えるウィンドウには他のプロセスが題名を読みに来るので、最後のエラーは書かない。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI SetFocus(HWND hwnd);

#define WM_CTLCOLORBTN 0x0135u
#define WM_CTLCOLORSTATIC 0x0138u
#define WM_CTLCOLOREDIT 0x0133u
#define SW_HIDE 0
#define SW_SHOW 5

static HINSTANCE module;
static HWND parent;

static LRESULT CALLBACK parent_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    name_first(hwnd);
    if (unlogged(msg, lparam)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    if (msg == WM_CTLCOLORBTN || msg == WM_CTLCOLORSTATIC || msg == WM_CTLCOLOREDIT) {
        indent();
        put_window("proc", hwnd);
        put_value(" msg", msg);
        put_value(" dc", wparam != 0);
        put_value(" control", (DWORD)GetDlgCtrlID((HWND)lparam));
        put("\r\n");
        depth++;
    } else {
        enter(hwnd, msg, wparam, lparam);
    }
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (msg == WM_CTLCOLORBTN || msg == WM_CTLCOLORSTATIC || msg == WM_CTLCOLOREDIT) {
        result = result != 0;
        leave(hwnd, msg, lparam, result);
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    leave(hwnd, msg, lparam, result);
    return result;
}

static HWND control(const char *name, const char *class_name, const char *text, DWORD style, int x, int y, int id) {
    HWND window;
    call_begin(name);
    window = CreateWindowExA(0, class_name, text, style, x, y, 60, 20, parent, (HMENU)id, module, NULL);
    call_end(name, window != NULL);
    put_family(name, window);
    put_window("focus", GetFocus());
    put("\r\n");
    drain();
    return window;
}

static void show(const char *name, HWND window, int command) {
    call_begin(name);
    call_end(name, (DWORD)ShowWindow(window, command));
    drain();
}

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);

#define WM_INITDIALOG 0x0110u
#define WM_TIMER 0x0113u

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    if (msg == WM_INITDIALOG) {
        SetTimer(hwnd, 1, 500, NULL);
        return TRUE;
    }
    if (msg == WM_TIMER) {
        HWND button = GetDlgItem(hwnd, 1);
        KillTimer(hwnd, 1);
        watch(1, button, "first");
        watch(2, GetDlgItem(hwnd, 2), "second");
        put_window("focus", GetFocus());
        put("\r\n");
        logging = 1;
        show("dialog.hide", button, SW_HIDE);
        put_window("focus", GetFocus());
        put("\r\n");
        logging = 0;
        EndDialog(hwnd, 2);
        return TRUE;
    }
    if (logging && !unlogged(msg, lparam)) {
        if (msg == 0x0136u || msg == WM_CTLCOLORBTN || msg == WM_CTLCOLORSTATIC) {
            /* WM_CTLCOLORDLG (0x136) と子の色の問いは、DC のハンドルが実行ごとに変わるので番号だけ書く。 */
            indent();
            put_window("dialog", hwnd);
            put_value(" msg", msg);
            put_value(" control", (DWORD)GetDlgCtrlID((HWND)lparam));
            put("\r\n");
        } else {
            enter(hwnd, msg, wparam, lparam);
            leave(hwnd, msg, lparam, 0);
        }
    }
    return FALSE;
}

void entry(void) {
    WNDCLASSA wc;
    HWND button;
    HWND other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("hidefocus: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = parent_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)16;
    wc.menu_name = NULL;
    wc.class_name = "SakeFocusParent";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeFocusParent", "SakeFocusParent", 0x80000000u, 100, 60, 200, 150, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    ShowWindow(parent, SW_SHOW);
    drain();
    logging = 1;
    watched_by_others = 1;
    button = control("button", "BUTTON", "Push", 0x50010001u, 10, 10, 1);
    other = control("other", "BUTTON", "Next", 0x50010000u, 80, 10, 2);
    call_begin("focus");
    call_end("focus", (DWORD)(SetFocus(button) != NULL));
    drain();
    show("button.hide", button, SW_HIDE);
    put_window("focus", GetFocus());
    put("\r\n");
    show("button.hide.again", button, SW_HIDE);
    show("button.show", button, SW_SHOW);
    put_window("focus", GetFocus());
    put("\r\n");
    logging = 0;
    DestroyWindow(parent);
    (void)other;
    put_value("dialog", (DWORD)DialogBoxParamA(module, "HIDEDLG", NULL, dialog_proc, 0));
    put("\r\n");
    put("hidefocus: end\r\n");
    ExitProcess(42);
}
