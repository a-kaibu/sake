/*
 * まだ隠れたダイアログの WM_INITDIALOG の中で作る、ゲストのクラスの子のウィンドウ (user32 の CreateWindowExA の WS_CHILD)。
 * 体験版 206195984562 (WinRAR の自己解凍書庫) は、LICENSEDLG の Edit を隠し、同じ所に "RarHtmlClassName" (様式 0x828、背景
 * COLOR_WINDOW + 1) の子を作って ShowWindow(SW_SHOW) と UpdateWindow を呼び、HTML の部品を中に置く。
 *
 * 子とダイアログの手続きが受けた全てのメッセージ・入るときの最後のエラー・CREATESTRUCTA・WM_SIZE と WM_MOVE の語、作った子の
 * 様式・位置・番号・兄弟の並び、呼び出しの答えと最後のエラーを順に書く。プロセスで最初のクラスのウィンドウと二つ目、
 * 子の番号のある子、作成を拒む子 (WM_NCCREATE の 0、WM_CREATE の -1)、WM_SIZE を返した後の MoveWindow、
 * DestroyWindow とダイアログごと消えるときを問う。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int cmd);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI MapWindowPoints(HWND from, HWND to, POINT *points, UINT count);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define WS_CHILD 0x40000000u
#define GW_HWNDNEXT 2u
#define GW_HWNDPREV 3u
#define GW_CHILD 5u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define GWL_ID (-12)
#define WM_INITDIALOG 0x0110u
#define WM_PARENTNOTIFY 0x0210u
/* 最後の入力がキーかマウスかで来るかが変わるので書かない。 */
#define WM_UPDATEUISTATE 0x0128u
#define MARK 1234u
#define PARAM 0x5a5au

static HWND dialog;
static HWND child;
static UINT refused;

static void word(DWORD value) {
    HWND hwnd = (HWND)value;
    if (value <= 0xFFFFu) {
        put_hex(value);
    } else if (hwnd == dialog) {
        put("dialog");
    } else if (hwnd == child) {
        put("child");
    } else if (IsWindow(hwnd) && GetParent(hwnd) == dialog) {
        put("item ");
        put_hex((DWORD)GetDlgCtrlID(hwnd));
    } else {
        put("big");
    }
}

static void message(const char *who, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD error = GetLastError();
    put(who);
    put(" ");
    put_hex(msg);
    put(" ");
    if (msg == WM_PARENTNOTIFY || msg == WM_SIZE || msg == WM_MOVE) {
        put_hex(wparam);
    } else {
        word(wparam);
    }
    put(" ");
    if (msg == WM_SIZE || (msg == WM_MOVE && who[2] == 'c')) {
        put_hex((DWORD)lparam);
    } else {
        word((DWORD)lparam);
    }
    if (msg == 0x46u || msg == 0x47u) {
        const DWORD *pos = (const DWORD *)lparam;
        put(" after=");
        word(pos[1]);
        put(" at ");
        put_hex(pos[2]);
        put(",");
        put_hex(pos[3]);
        put(" size ");
        put_hex(pos[4]);
        put(",");
        put_hex(pos[5]);
        put(" flags=");
        put_hex(pos[6]);
    }
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(error);
}

static void created(const CREATESTRUCTA *cs) {
    DWORD error = GetLastError();
    line("    cs.param", (DWORD)cs->create_params);
    line("    cs.menu", (DWORD)cs->menu);
    line("    cs.parent", (DWORD)(cs->parent == dialog));
    line("    cs.x", (DWORD)cs->x);
    line("    cs.y", (DWORD)cs->y);
    line("    cs.cx", (DWORD)cs->cx);
    line("    cs.cy", (DWORD)cs->cy);
    line("    cs.style", (DWORD)cs->style);
    line("    cs.ex", cs->ex_style);
    line("    cs.name.null", (DWORD)(cs->name == NULL));
    SetLastError(error);
}

static void describe(HWND hwnd) {
    RECT rect, client;
    GetWindowRect(hwnd, &rect);
    MapWindowPoints(NULL, dialog, (POINT *)&rect, 2);
    GetClientRect(hwnd, &client);
    line("  style", (DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    line("  ex", (DWORD)GetWindowLongA(hwnd, GWL_EXSTYLE));
    line("  id", (DWORD)GetWindowLongA(hwnd, GWL_ID));
    line("  ctrl", (DWORD)GetDlgCtrlID(hwnd));
    line("  left", (DWORD)rect.left);
    line("  top", (DWORD)rect.top);
    line("  right", (DWORD)rect.right);
    line("  bottom", (DWORD)rect.bottom);
    line("  client.cx", (DWORD)client.right);
    line("  client.cy", (DWORD)client.bottom);
    line("  visible", (DWORD)IsWindowVisible(hwnd));
    put("  parent=");
    word((DWORD)GetParent(hwnd));
    put(" first=");
    word((DWORD)GetWindow(dialog, GW_CHILD));
    put(" prev=");
    word((DWORD)GetWindow(hwnd, GW_HWNDPREV));
    put(" next=");
    word((DWORD)GetWindow(hwnd, GW_HWNDNEXT));
    put(" focus=");
    word((DWORD)GetFocus());
    put("\r\n");
}

static LRESULT CALLBACK child_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (msg == WM_UPDATEUISTATE) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    if (msg == WM_NCCREATE) {
        child = hwnd;
    }
    message("  c", msg, wparam, lparam);
    if (msg == WM_NCCREATE) {
        created((const CREATESTRUCTA *)lparam);
    }
    if (msg == refused) {
        return msg == WM_CREATE ? -1 : 0;
    }
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    put("  c.def ");
    put_hex(msg);
    put(" ");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    return result;
}

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static HWND make(const char *label, int id) {
    HWND made;
    put(label);
    put(":\r\n");
    child = NULL;
    SetLastError(MARK);
    made = CreateWindowExA(0, "SakeHtmlHost", NULL, WS_CHILD, 0x84, 0xE, 0x1CD, 0xC6, dialog, (HMENU)id, GetModuleHandleA(NULL), (LPVOID)PARAM);
    answer("  created", (DWORD)(made != NULL));
    return made;
}

static void init(void) {
    HWND first, second;
    SetLastError(MARK);
    answer("  hide.edit", (DWORD)ShowWindow(GetDlgItem(dialog, 101), 0));
    first = make("first", 0);
    describe(first);
    SetLastError(MARK);
    answer("  show", (DWORD)ShowWindow(first, 5));
    describe(first);
    SetLastError(MARK);
    answer("  show.again", (DWORD)ShowWindow(first, 5));
    SetLastError(MARK);
    answer("  update", (DWORD)UpdateWindow(first));
    SetLastError(MARK);
    answer("  move", (DWORD)MoveWindow(first, 0x80, 0x10, 0x100, 0x90, TRUE));
    describe(first);
    SetLastError(MARK);
    answer("  hide", (DWORD)ShowWindow(first, 0));
    SetLastError(MARK);
    answer("  show.back", (DWORD)ShowWindow(first, 5));
    second = make("second", 0x77);
    describe(second);
    SetLastError(MARK);
    answer("  destroy", (DWORD)DestroyWindow(second));
    refused = WM_NCCREATE;
    make("refused.nccreate", 0);
    refused = WM_CREATE;
    make("refused.create", 0);
    refused = 0;
    child = first;
    SetLastError(MARK);
    answer("  end", (DWORD)EndDialog(dialog, 9));
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (dialog == NULL) {
        dialog = hwnd;
    }
    if (msg != 0x0030u && msg != 0x0138u && msg != 0x0135u && msg != WM_UPDATEUISTATE) {
        message("  d", msg, wparam, lparam);
    }
    if (msg == WM_INITDIALOG) {
        init();
        return TRUE;
    }
    return FALSE;
}

void entry(void) {
    WNDCLASSA wc;
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgchild: start\r\n");
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    wc.style = 0x828u;
    wc.proc = child_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = "SakeHtmlHost";
    line("class", (DWORD)(RegisterClassA(&wc) != 0));
    SetLastError(MARK);
    answer("result", (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), "CHILDDLG", NULL, dialog_proc, 0));
    put("dlgchild: end\r\n");
    ExitProcess(42);
}
