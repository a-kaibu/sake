/*
 * 見えるウィンドウの中の子のダイアログ (プロパティシートのページの作り方) を問うゲスト。
 *
 * 枠の無いポップアップを見せ、その中に WS_VISIBLE のテンプレートと隠れたテンプレートの子のダイアログを CreateDialogParamA で作り、
 * シートがページを替えるのと同じく ShowWindow で入れ替え、見えるまま壊す。ダイアログの手続きと親の手続きが受けるメッセージを
 * 入れ子の深さをつけて全て書く (guest/winlog.h)。見えるウィンドウには他のプロセスが題名を読みに来るので、最後のエラーは書かない。
 */
#include "winlog.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT HWND WINAPI CreateDialogParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI GetFocus(void);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define WM_SETFONT 0x0030u
#define WM_INITDIALOG 0x0110u
#define WM_CTLCOLORDLG 0x0136u
#define WM_CTLCOLORSTATIC 0x0138u
#define SW_HIDE 0
#define SW_SHOW 5

static HINSTANCE module;
static HWND parent;
static int init_answer;

/* 引数がフォントや DC のハンドル (値は実行ごとに変わる) のメッセージは、0 でないかと、色を問うコントロールの番号を書く。 */
static void handles(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    indent();
    put_window("proc", hwnd);
    put_value(" msg", msg);
    put_value(" handle", wparam != 0);
    if (msg == WM_SETFONT) {
        put_value(" lparam", (DWORD)lparam);
    } else if ((HWND)lparam == hwnd) {
        put(" control=self");
    } else {
        put_value(" control", (DWORD)GetDlgCtrlID((HWND)lparam));
    }
    put("\r\n");
    depth++;
}

static LRESULT CALLBACK page_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT answer;
    name_first(hwnd);
    answer = msg == WM_INITDIALOG ? init_answer : FALSE;
    if (unlogged(msg, lparam)) {
        return answer;
    }
    if (msg == WM_SETFONT || (msg >= WM_CTLCOLORDLG - 1u && msg <= WM_CTLCOLORSTATIC)) {
        handles(hwnd, msg, wparam, lparam);
    } else {
        enter(hwnd, msg, wparam, lparam);
    }
    leave(hwnd, msg, lparam, answer);
    return answer;
}

static HWND page(int slot, const char *name, const char *resource, int answer) {
    HWND window;
    init_answer = answer;
    call_begin(name);
    name_next(slot, name);
    window = CreateDialogParamA(module, resource, parent, page_proc, 0x1234);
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

static void destroy(const char *name, HWND window) {
    call_begin(name);
    call_end(name, (DWORD)DestroyWindow(window));
    drain();
}

void entry(void) {
    WNDCLASSA wc;
    DWORD fonts = 0;
    HWND first;
    HWND second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgpage: start\r\n");
    module = GetModuleHandleA(NULL);
    put_value("font.added", AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL);
    put("\r\n");
    wc.style = 0;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)16;
    wc.menu_name = NULL;
    wc.class_name = "SakePageParent";
    put_value("class.parent", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakePageParent", "SakePageParent", 0x80000000u, 100, 60, 300, 200, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    ShowWindow(parent, SW_SHOW);
    drain();
    logging = 1;
    watched_by_others = 1;
    first = page(1, "first", "SHOWNPAGE", TRUE);
    second = page(2, "second", "HIDDENPAGE", FALSE);
    show("second.show", second, SW_SHOW);
    show("first.hide", first, SW_HIDE);
    show("first.show", first, SW_SHOW);
    show("second.hide", second, SW_HIDE);
    destroy("first.destroy", first);
    destroy("second.destroy", second);
    logging = 0;
    DestroyWindow(parent);
    put("dlgpage: end\r\n");
    ExitProcess(42);
}
