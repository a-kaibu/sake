/*
 * 最大化した、メニューのあるウィンドウの DrawMenuBar を呼ぶゲスト (user32、Castle of the Winds の遊びの画面の順)。
 *
 * guest/showmax.c の最大化の後に、見える子の無いときと、見える枠線だけの子があるときに DrawMenuBar を呼び、届くメッセージ
 * (guest/winlog.h) と長方形とスタイルを書く。続けて、無効にしたとき (モーダルの箱の持ち主) の DrawMenuBar を、最大化した
 * ウィンドウで呼ぶ (最大化していないウィンドウは guest/disbar.c)。最後に、持ち主にした箱が前面にある間の、後ろの
 * 本体の DrawMenuBar と SetMenu を呼ぶ。箱が前面にある間の、無効の本体とその子への SetFocus も書く。最後に、描き直しの待ちのある
 * 本体の DrawMenuBar と、その後の待ちの長方形を書く。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#define AFTER_MAXIMIZE draw_bar_when_zoomed
#include "showmax.c"

IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

static void draw_bar(const char *when, HWND window) {
    BOOL drawn;
    logging = 1;
    call_begin(when);
    drawn = DrawMenuBar(window);
    call_end(when, (DWORD)drawn);
    drain();
    logging = 0;
    state(when, window);
}

static WNDPROC plain_proc;
static HWND inner;

/* 無効の本体か、その子へのフォーカス (Castle of the Winds の遊びの画面の順)。 */
static void focus_disabled(const char *when, HWND target) {
    HWND before;
    logging = 1;
    call_begin(when);
    before = SetFocus(target);
    call_end(when, before != NULL);
    put_window(" focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put("\r\n");
    drain();
    logging = 0;
}

/* WM_UAHDRAWMENU の旗と、WM_UAHDRAWMENUITEM の項目の状態 (非活性の色で描くか) を書く。 */
static LRESULT CALLBACK menu_state_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg == 0x0091u) {
        put_value("    menu_flags", ((const DWORD *)lparam)[2]);
        put("\r\n");
    }
    if (logging && msg == 0x0092u) {
        put_value("    item_state", ((const DWORD *)lparam)[4]);
        put("\r\n");
    }
    return CallWindowProcA(plain_proc, hwnd, msg, wparam, lparam);
}

/* 箱が前面にある間に、持ち主を押せるようにして枠を描き直させる (Castle of the Winds の遊びの画面の順)。 */
static LRESULT CALLBACK box_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    static HWND owner;
    (void)wparam;
    if (msg == 0x0110u) {
        owner = (HWND)lparam;
        SetTimer(hwnd, 1, 200, NULL);
        return TRUE;
    }
    if (msg == 0x0113u) {
        focus_disabled("focus_child", inner);
        focus_disabled("focus_owner", owner);
        EnableWindow(owner, TRUE);
        plain_proc = (WNDPROC)SetWindowLongA(owner, -4, (LONG)menu_state_proc);
        draw_bar("behind_box", owner);
        {
            HMENU other = CreateMenu();
            AppendMenuA(other, 0, 200u, "&Game");
            logging = 1;
            call_begin("set_behind");
            call_end("set_behind", (DWORD)SetMenu(owner, other));
            drain();
            logging = 0;
        }
        EndDialog(hwnd, 1);
        return TRUE;
    }
    return FALSE;
}

static void draw_bar_when_zoomed(HWND window, HINSTANCE module) {
    HWND child;
    draw_bar("alone", window);
    logging = 1;
    name_next(1, "child");
    call_begin("child");
    child = CreateWindowExA(0, "SakeShowMax", "", 0x50800000u, 0, 0, 100, 80, window, NULL, module, NULL);
    call_end("child", child != NULL);
    inner = child;
    drain();
    logging = 0;
    draw_bar("with_child", window);
    EnableWindow(window, FALSE);
    drain();
    draw_bar("disabled_zoomed", window);
    EnableWindow(window, TRUE);
    drain();
    DialogBoxIndirectParamA(module, built, window, box_proc, (LPARAM)window);
    drain();
    {
        static const RECT part = {10, 100, 600, 400};
        RECT waiting;
        InvalidateRect(window, &part, 1);
        logging = 1;
        call_begin("waiting");
        call_end("waiting", (DWORD)DrawMenuBar(window));
        GetUpdateRect(window, &waiting, 0);
        put_rect("update", &waiting);
        put("\r\n");
        drain();
        logging = 0;
    }
}
