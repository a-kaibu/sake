/*
 * CreateWindowExA が WM_CREATE の後で最後のエラーを 0 にする条件。WM_CREATE の終わりに MARK を置き、戻った後の最後のエラーを書く。
 *
 * - first: プロセスの最初のウィンドウ。
 * - 名前の plain は何もせず、child は子のボタンを作り、focus は作った子にフォーカスを置く。
 * - alone はスレッドに他のウィンドウの無いとき、beside は隠れたウィンドウが別にあるとき、active は活性のウィンドウが別にあるとき。
 * - popup は題名の欄の無いポップアップ。
 */
#include "out.h"
#include "user.h"

IMPORT LRESULT WINAPI DefDlgProcA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);

#define MARK 1234u
#define CLASS_NAME "SakeCreateEnd"
#define PLAIN 0
#define CHILD 1
#define FOCUS 2
#define CAPTION 0x00400000u
#define POPUP 0x80000000u

static int action;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0001u) {
        HWND child = NULL;
        if (action != PLAIN) {
            child = CreateWindowExA(0, "BUTTON", NULL, 0x50010000u, 10, 10, 60, 24, hwnd, (HMENU)100, GetModuleHandleA(NULL), NULL);
        }
        if (action == FOCUS) {
            SetFocus(child);
        }
        SetLastError(MARK);
        return 0;
    }
    return DefDlgProcA(hwnd, msg, wparam, lparam);
}

static HWND make(const char *name, DWORD style, int kind) {
    HWND made;
    DWORD error;
    action = kind;
    SetLastError(MARK);
    made = CreateWindowExA(0, CLASS_NAME, CLASS_NAME, style, 40, 40, 300, 150, NULL, NULL, GetModuleHandleA(NULL), NULL);
    error = GetLastError();
    put(name);
    put(" made=");
    put_hex(made != NULL);
    put(" error=");
    put_hex(error);
    put(" active=");
    put_hex(made != NULL && GetActiveWindow() == made);
    put("\r\n");
    return made;
}

void entry(void) {
    WNDCLASSA wc;
    HWND other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("createend: start\r\n");
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 30;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    put("class=");
    put_hex(RegisterClassA(&wc) != 0);
    put("\r\n");
    DestroyWindow(make("first.plain", CAPTION, PLAIN));
    DestroyWindow(make("alone.plain", CAPTION, PLAIN));
    DestroyWindow(make("alone.child", CAPTION, CHILD));
    DestroyWindow(make("alone.focus", CAPTION, FOCUS));
    DestroyWindow(make("alone.focus.again", CAPTION, FOCUS));
    DestroyWindow(make("popup.alone.plain", POPUP, PLAIN));
    DestroyWindow(make("popup.alone.focus", POPUP, FOCUS));
    other = make("beside.other", CAPTION, PLAIN);
    DestroyWindow(make("beside.plain", CAPTION, PLAIN));
    DestroyWindow(make("beside.child", CAPTION, CHILD));
    DestroyWindow(make("beside.focus", CAPTION, FOCUS));
    DestroyWindow(make("popup.beside.focus", POPUP, FOCUS));
    DestroyWindow(other);
    other = make("active.other", CAPTION, FOCUS);
    DestroyWindow(make("active.plain", CAPTION, PLAIN));
    DestroyWindow(make("active.focus", CAPTION, FOCUS));
    DestroyWindow(other);
    put("createend: exit\r\n");
    ExitProcess(42);
}
