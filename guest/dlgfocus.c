/*
 * 作っている途中の隠れたダイアログの中で、ダイアログ自身・コンボボックス・他の子へフォーカスを移すときのメッセージの順 (user32 の
 * SetFocus と、DefDlgProcA・コンボボックスの手続きの WM_SETFOCUS・WM_KILLFOCUS)。体験版 206195984562 (WinRAR の自己解凍書庫) の
 * HTML の部品は、閉じるときにフォーカスを STARTDLG へ戻す。
 *
 * コンボボックスとその中の Edit と、ただの Edit は手続きを差し替えて、受けたメッセージを書いてから元の手続きへ渡す。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define GW_CHILD 5u
#define GWL_WNDPROC (-4)
#define WM_ACTIVATEAPP 0x001Cu
#define WM_GETOBJECT 0x003Du
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_INITDIALOG 0x0110u
#define WM_UPDATEUISTATE 0x0128u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_GETICON 0x007Fu
#define WM_IME_NOTIFY 0x0282u
#define MARK 1234u

#define WM_SETFOCUS 0x0007u
#define WM_SETTEXT 0x000Cu
#define CB_ADDSTRING 0x0143u
#define CB_SETCURSEL 0x014Eu
#define EM_GETSEL 0x00B0u
#define EM_SETSEL 0x00B1u
#define EM_GETPASSWORDCHAR 0x00D2u

enum { DIALOG, HELD, COMBO, EDIT, PLAIN, WINDOWS };

static HWND windows[WINDOWS];
static WNDPROC procs[WINDOWS];
static int logging;

static void word(DWORD value) {
    static const char *const names[WINDOWS] = {"dialog", "held", "combo", "edit", "plain"};
    int i;
    if (value == 0) {
        put("0");
        return;
    }
    for (i = 0; i < WINDOWS; i++) {
        if ((DWORD)windows[i] == value) {
            put(names[i]);
            return;
        }
    }
    put_hex(value);
}

/* 外から送られるものと、最後の入力や前面だったアプリ、他のプロセスのウィンドウとの重なりで変わるもの (WM_WINDOWPOSCHANGED と、その間に届く WM_GETICON) は書かない。 */
static void heard(int who, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (!logging || msg == WM_GETOBJECT || msg == WM_IME_NOTIFY || msg == WM_UPDATEUISTATE || msg == WM_WINDOWPOSCHANGED || msg == WM_GETICON || msg >= 0xC000u) {
        return;
    }
    put("  ");
    word((DWORD)windows[who]);
    put(" ");
    put_hex(msg);
    put(" ");
    word(wparam);
    put(" ");
    if (msg == WM_ACTIVATEAPP || msg == WM_WINDOWPOSCHANGING || msg == WM_SETTEXT) {
        put("-");
    } else {
        word((DWORD)lparam);
    }
    /* 入力文脈を外すかで変わる値 (IME の有無)。 */
    if (who != HELD || msg != WM_SETFOCUS) {
        put(" error=");
        put_hex(GetLastError());
    }
    put("\r\n");
}

static LRESULT CALLBACK held_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    heard(HELD, msg, wparam, lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK combo_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    heard(COMBO, msg, wparam, lparam);
    return CallWindowProcA(procs[COMBO], hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK edit_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    heard(EDIT, msg, wparam, lparam);
    return CallWindowProcA(procs[EDIT], hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK plain_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    heard(PLAIN, msg, wparam, lparam);
    return CallWindowProcA(procs[PLAIN], hwnd, msg, wparam, lparam);
}

/* Edit の選択: EM_GETSEL の答えと、書き込む二つの値。 */
static void selection(int who) {
    DWORD from = MARK, to = MARK, error;
    LRESULT result;
    SetLastError(MARK);
    result = SendMessageA(windows[who], EM_GETSEL, (WPARAM)&from, (LPARAM)&to);
    error = GetLastError();
    put(" ");
    word((DWORD)windows[who]);
    put("=");
    put_hex((DWORD)result);
    put(",");
    put_hex(from);
    put(",");
    put_hex(to);
    put(",");
    put_hex(error);
}

static void select(int who, WPARAM from, LPARAM to) {
    DWORD error;
    LRESULT result;
    SetLastError(MARK);
    result = SendMessageA(windows[who], EM_SETSEL, from, to);
    error = GetLastError();
    put("select ");
    put_hex(from);
    put(" ");
    put_hex((DWORD)to);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    selection(who);
    put("\r\n");
}

static void text(int who, LPCSTR value) {
    BOOL done;
    DWORD error;
    put("set text\r\n");
    SetLastError(MARK);
    logging = 1;
    done = SetWindowTextA(windows[who], value);
    logging = 0;
    error = GetLastError();
    put("  done=");
    put_hex((DWORD)done);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

/* 一覧の項目を選ぶと替わる、中の Edit の文字と選択。 */
static void pick(WPARAM index) {
    LRESULT result;
    put("pick ");
    put_hex(index);
    put("\r\n");
    SetLastError(MARK);
    logging = 1;
    result = SendMessageA(windows[COMBO], CB_SETCURSEL, index, 0);
    logging = 0;
    put("  result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    selection(EDIT);
    put("\r\n");
}

/* CB_SETCURSEL の最後のエラー: 項目の無い一覧、選んでいない一覧、選んだ一覧で、一覧の外の番号と -1 と中の番号。 */
static void cursel(const char *label, HWND box, WPARAM index) {
    LRESULT result;
    DWORD error;
    char got[16];
    SetLastError(MARK);
    result = SendMessageA(box, CB_SETCURSEL, index, 0);
    error = GetLastError();
    put(label);
    put(" ");
    put_hex(index);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put(" text=");
    got[0] = 0;
    SendMessageA(box, 0x000Du, sizeof got, (LPARAM)got);
    put(got);
    put("\r\n");
}

static void cursels(HWND box) {
    static const char *const names[3] = {"one", "two", "three"};
    int i;
    cursel("empty", box, 5);
    cursel("empty", box, 0xFFFFFFFFu);
    for (i = 0; i < 3; i++) {
        SendMessageA(box, CB_ADDSTRING, 0, (LPARAM)names[i]);
        cursel("added", box, 5);
    }
    cursel("choose", box, 1);
    cursel("outside", box, 5);
    cursel("outside", box, 5);
    cursel("choose", box, 2);
    cursel("clear", box, 0xFFFFFFFFu);
    cursel("clear", box, 0xFFFFFFFFu);
}

static void selects(int who) {
    select(who, 2, 4);
    select(who, 4, 2);
    select(who, 0xFFFFFFFFu, 0);
    select(who, 1, -1);
    select(who, 0, -1);
    select(who, 3, 3);
    select(who, 10, 20);
    select(who, 20, 1);
    select(who, 0xFFFFFFFEu, 2);
    select(who, 1, -2);
    select(who, 0xFFFFFFFFu, 3);
    text(who, "xy");
    put("text");
    selection(who);
    put(" password=");
    put_hex((DWORD)SendMessageA(windows[who], EM_GETPASSWORDCHAR, 0, 0));
    put("\r\n");
}

static void focus(const char *label, int to) {
    HWND before;
    put(label);
    put("\r\n");
    SetLastError(MARK);
    logging = 1;
    before = SetFocus(windows[to]);
    logging = 0;
    put("  before=");
    word((DWORD)before);
    put(" focus=");
    word((DWORD)GetFocus());
    put(" error=");
    put_hex(GetLastError());
    selection(EDIT);
    selection(PLAIN);
    put("\r\n");
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    heard(DIALOG, msg, wparam, lparam);
    if (msg == WM_INITDIALOG) {
        windows[DIALOG] = hwnd;
        windows[COMBO] = GetDlgItem(hwnd, 101);
        windows[EDIT] = GetWindow(windows[COMBO], GW_CHILD);
        windows[PLAIN] = GetDlgItem(hwnd, 102);
        text(COMBO, "abcdef");
        text(PLAIN, "ghijkl");
        cursels(GetDlgItem(hwnd, 103));
        cursels(GetDlgItem(hwnd, 104));
        windows[HELD] = CreateWindowExA(0, "SakeHeld", NULL, 0x40000000u, 10, 10, 100, 40, hwnd, NULL, GetModuleHandleA(NULL), NULL);
        procs[COMBO] = (WNDPROC)SetWindowLongA(windows[COMBO], GWL_WNDPROC, (LONG)combo_proc);
        procs[EDIT] = (WNDPROC)SetWindowLongA(windows[EDIT], GWL_WNDPROC, (LONG)edit_proc);
        procs[PLAIN] = (WNDPROC)SetWindowLongA(windows[PLAIN], GWL_WNDPROC, (LONG)plain_proc);
        focus("held", HELD);
        focus("dialog", DIALOG);
        focus("held.again", HELD);
        focus("combo", COMBO);
        select(EDIT, 1, 3);
        select(EDIT, 0xFFFFFFFFu, 0);
        focus("combo.again", COMBO);
        focus("dialog.again", DIALOG);
        focus("plain", PLAIN);
        select(PLAIN, 2, 5);
        focus("combo.from.plain", COMBO);
        focus("plain.again", PLAIN);
        focus("held.last", HELD);
        selects(EDIT);
        line("add", (DWORD)SendMessageA(windows[COMBO], CB_ADDSTRING, 0, (LPARAM) "first"));
        select(EDIT, 1, 2);
        pick(0);
        pick(5);
        selects(PLAIN);
        text(PLAIN, "xy");
        text(PLAIN, "");
        text(PLAIN, "");
        pick(5);
        text(COMBO, "outer");
        text(COMBO, "");
        text(COMBO, "");
        procs[EDIT] = (WNDPROC)SetWindowLongA(GetWindow(GetDlgItem(hwnd, 103), GW_CHILD), GWL_WNDPROC, (LONG)edit_proc);
        put("inner\r\n");
        cursel("outside", GetDlgItem(hwnd, 103), 5);
        cursel("choose", GetDlgItem(hwnd, 103), 1);
        cursel("outside", GetDlgItem(hwnd, 103), 5);
        put("end\r\n");
        logging = 1;
        EndDialog(hwnd, 7);
        return TRUE;
    }
    return FALSE;
}

void entry(void) {
    WNDCLASSA wc;
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgfocus: start\r\n");
    wc.style = 0;
    wc.proc = held_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = "SakeHeld";
    line("class", (DWORD)(RegisterClassA(&wc) != 0));
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    line("result", (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), "COMBODLG", NULL, dialog_proc, 0));
    put("dlgfocus: end\r\n");
    ExitProcess(42);
}
