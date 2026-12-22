/*
 * WM_INITDIALOG の中で閉じた隠れたダイアログの手続きが、次の WM_CHANGEUISTATE を受けるときの最後のエラーの縦断シナリオ (user32 の
 * DialogBoxParamA・CreateWindowExA・ShowWindow・DestroyWindow・EndDialog)。guest/oncedialog.c では 1234 のまま、guest/childdlg.c では 0 に
 * なるので、子を作る・見せる・壊すと、クラスの様式・カーソル・背景のどれが替えるかを一つずつ変えて問う
 * (どれでもなく、プロセスで最初のダイアログだけが 0 にする)。
 *
 * 場合ごとに同じダイアログ (OK のボタンだけ) を出し、WM_INITDIALOG の終わりに最後のエラーを 1234 にして、後のメッセージの番号と受けた
 * ときの最後のエラーを書く。最初のダイアログの後で、
 * GetSystemMetrics の SM_CXSCREEN と、最初の SM_CXSIZE が最後のエラーを 0 にするかを書く (その前に、ダイアログの DefDlgProcA(hwnd, ..) と
 * ボタンの既定の手続きが、作成から破棄までのメッセージを処理している)。
 */
#include "winlog.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT int WINAPI GetSystemMetrics(int index);

#define WM_INITDIALOG 0x0110u
#define SW_SHOW 5
#define SM_CXSCREEN 0
#define SM_CXSIZE 0x1E
#define MAKE 1u
#define SHOW 2u
#define DESTROY 4u
#define ANSWER 8u

static HINSTANCE module;
static const char *class_name;
static DWORD actions;
static int started;

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD entered = GetLastError();
    (void)wparam;
    (void)lparam;
    if (msg == WM_INITDIALOG) {
        HWND child;
        started = 1;
        if (actions & MAKE) {
            child = CreateWindowExA(0, class_name, NULL, 0x40000000u, 20, 30, 200, 100, hwnd, NULL, module, NULL);
            if (actions & SHOW) {
                ShowWindow(child, SW_SHOW);
            }
            if (actions & DESTROY) {
                DestroyWindow(child);
            }
        }
        SetLastError(MARK);
        EndDialog(hwnd, 5);
        put_value("  end", GetLastError());
        put("\r\n");
        SetLastError(MARK);
        return (actions & ANSWER) != 0;
    }
    /* WM_UPDATEUISTATE (0x0128) は、最後の入力がキーかマウスかで来るかが変わる。 */
    if (started && msg != 0x0128u) {
        put_value("  msg", msg);
        put_value(" entered", entered);
        put("\r\n");
        SetLastError(entered);
    }
    return FALSE;
}

static void run(const char *name, const char *child_class, DWORD wanted) {
    class_name = child_class;
    actions = wanted;
    started = 0;
    put(name);
    put("\r\n");
    SetLastError(MARK);
    put_value("  result", (DWORD)DialogBoxParamA(module, "CHILDWNDDLG", NULL, dialog_proc, 0));
    put_value(" error", GetLastError());
    put("\r\n");
}

static void class(const char *name, UINT style, HCURSOR cursor, HBRUSH background) {
    WNDCLASSA wc;
    wc.style = style;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = cursor;
    wc.background = background;
    wc.menu_name = NULL;
    wc.class_name = name;
    put_value(name, RegisterClassA(&wc) != 0);
    put("\r\n");
}

void entry(void) {
    DWORD fonts = 0;
    HCURSOR arrow;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childdlgerr: start\r\n");
    module = GetModuleHandleA(NULL);
    AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts);
    arrow = LoadCursorA(NULL, (LPCSTR)32512);
    class("SakePlain", 0, NULL, NULL);
    class("SakeCursor", 0, arrow, NULL);
    class("SakeBrush", 0, NULL, (HBRUSH)6);
    class("SakeSave", 0x800, NULL, NULL);
    class("SakeOwn", 0x28, NULL, NULL);
    class("SakeAll", 0x828, arrow, (HBRUSH)6);
    run("none", NULL, ANSWER);
    SetLastError(MARK);
    GetSystemMetrics(SM_CXSCREEN);
    put_value("metric.error", GetLastError());
    SetLastError(MARK);
    GetSystemMetrics(SM_CXSIZE);
    put_value(" size.error", GetLastError());
    put("\r\n");
    run("none.false", NULL, 0);
    run("plain.make", "SakePlain", MAKE | ANSWER);
    run("plain.show", "SakePlain", MAKE | SHOW | ANSWER);
    run("plain.show.false", "SakePlain", MAKE | SHOW);
    run("plain.destroy", "SakePlain", MAKE | DESTROY | ANSWER);
    run("plain.show.destroy", "SakePlain", MAKE | SHOW | DESTROY | ANSWER);
    run("cursor.show", "SakeCursor", MAKE | SHOW | ANSWER);
    run("brush.show", "SakeBrush", MAKE | SHOW | ANSWER);
    run("save.show", "SakeSave", MAKE | SHOW | ANSWER);
    run("own.show", "SakeOwn", MAKE | SHOW | ANSWER);
    run("all.make", "SakeAll", MAKE | ANSWER);
    run("all.show", "SakeAll", MAKE | SHOW | ANSWER);
    run("all.show.destroy", "SakeAll", MAKE | SHOW | DESTROY | ANSWER);
    run("none.again", NULL, ANSWER);
    put("childdlgerr: end\r\n");
    ExitProcess(42);
}
