/*
 * 持ち主のあるモーダルのダイアログ (user32 の DialogBoxParamA の hWndParent)。体験版 206195984562 (WinRAR の自己解凍書庫) は、
 * まだ隠れた STARTDLG の WM_INITDIALOG の中で LICENSEDLG を STARTDLG を持ち主にして開き、使用許諾の文が無ければその
 * WM_INITDIALOG の中で EndDialog(1) して閉じる。
 *
 * 外のダイアログの WM_INITDIALOG の中で、同じ大きさの INNERDLG と小さい SMALLDLG を開き、二つの手続きが受けた全ての
 * メッセージ・持ち主と中のダイアログの有効・親・持ち主・様式・位置・答え・最後のエラーを順に書く。持ち主を子のボタンに
 * したときと、雛形が無いときも問う。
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
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);
IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *value, UINT ini);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT void WINAPI InitCommonControls(void);
IMPORT DWORD WINAPI GetSysColor(int index);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define GW_OWNER 4u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define GWL_HWNDPARENT (-8)
#define WM_INITDIALOG 0x0110u
#define SPI_GETWORKAREA 0x0030u
#define EM_EXLIMITTEXT 0x0435u
#define EM_SETBKGNDCOLOR 0x0443u
#define COLOR_BTNFACE 15
#define MARK 1234u

static HWND outer;
static HWND inner;

static void word(DWORD value) {
    HWND hwnd = (HWND)value;
    if (value == 0) {
        put("0");
    } else if (hwnd == outer) {
        put("outer");
    } else if (hwnd == inner) {
        put("inner");
    } else if (value > 0xFFFFu && IsWindow(hwnd) && GetParent(hwnd) != NULL && (GetParent(hwnd) == outer || GetParent(hwnd) == inner)) {
        put(GetParent(hwnd) == outer ? "o" : "i");
        put_hex((DWORD)GetDlgCtrlID(hwnd));
    } else if (value >= 0xC000u && value <= 0xFFFFu) {
        put("reg");
    } else if (value <= 0xFFFFu) {
        put_hex(value);
    } else {
        put("big");
    }
}

static void message(const char *who, UINT msg, WPARAM wparam, LPARAM lparam) {
    put(who);
    put(" ");
    word(msg);
    put(" ");
    word(wparam);
    put(" ");
    word((DWORD)lparam);
    if (msg == 0x46u || msg == 0x47u) {
        const DWORD *pos = (const DWORD *)lparam;
        put(" pos=");
        word(pos[0]);
        put(" after=");
        word(pos[1]);
        put(" flags=");
        put_hex(pos[6]);
    }
    put(" enabled=");
    put_hex((DWORD)IsWindowEnabled(outer));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void describe(HWND hwnd) {
    RECT rect, work;
    GetWindowRect(hwnd, &rect);
    SystemParametersInfoA(SPI_GETWORKAREA, 0, &work, 0);
    line("style", (DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    line("ex", (DWORD)GetWindowLongA(hwnd, GWL_EXSTYLE));
    put("parent=");
    word((DWORD)GetParent(hwnd));
    put(" owner=");
    word((DWORD)GetWindow(hwnd, GW_OWNER));
    put(" hwndparent=");
    word((DWORD)GetWindowLongA(hwnd, GWL_HWNDPARENT));
    put(" focus=");
    word((DWORD)GetFocus());
    put("\r\n");
    line("width", (DWORD)(rect.right - rect.left));
    line("height", (DWORD)(rect.bottom - rect.top));
    line("center_dx", (DWORD)((rect.left + rect.right) - (work.left + work.right)));
    line("center_dy", (DWORD)((rect.top + rect.bottom) - (work.top + work.bottom)));
    line("visible", (DWORD)IsWindowVisible(hwnd));
    line("enabled.inner", (DWORD)IsWindowEnabled(hwnd));
    line("enabled.outer", (DWORD)IsWindowEnabled(outer));
}

static LRESULT CALLBACK inner_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (inner == NULL) {
        inner = hwnd;
    }
    message("i", msg, wparam, lparam);
    if (msg == WM_INITDIALOG) {
        HWND edit = GetDlgItem(hwnd, 101);
        describe(hwnd);
        if (edit != NULL) {
            SetLastError(MARK);
            line("edit.exlimit", (DWORD)SendMessageA(edit, EM_EXLIMITTEXT, 0, 0x10000));
            line("edit.exlimit.error", GetLastError());
            SetLastError(MARK);
            line("edit.background", (DWORD)SendMessageA(edit, EM_SETBKGNDCOLOR, 0, (LPARAM)GetSysColor(COLOR_BTNFACE)));
            line("edit.background.error", GetLastError());
        }
        SetLastError(MARK);
        line("end", (DWORD)EndDialog(hwnd, 1));
        line("end.error", GetLastError());
        line("end.enabled.outer", (DWORD)IsWindowEnabled(outer));
        return TRUE;
    }
    return FALSE;
}

static void open(const char *label, const char *name, HWND owner) {
    LRESULT got;
    inner = NULL;
    put(label);
    put(": open\r\n");
    SetLastError(MARK);
    got = DialogBoxParamA(GetModuleHandleA(NULL), name, owner, inner_proc, 0x1234);
    put(label);
    put(".result=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put(" outer.enabled=");
    put_hex((DWORD)IsWindowEnabled(outer));
    put(" alive=");
    put_hex((DWORD)IsWindow(inner));
    put(" focus=");
    word((DWORD)GetFocus());
    put("\r\n");
}

static LRESULT CALLBACK outer_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (outer == NULL) {
        outer = hwnd;
    }
    message("o", msg, wparam, lparam);
    if (msg == WM_INITDIALOG) {
        open("license", "INNERDLG", hwnd);
        open("small", "SMALLDLG", hwnd);
        open("again", "SMALLDLG", hwnd);
        open("line", "LINEDLG", hwnd);
        open("child", "SMALLDLG", GetDlgItem(hwnd, 1));
        open("missing", "NODIALOG", hwnd);
        EndDialog(hwnd, 7);
        return TRUE;
    }
    return FALSE;
}

void entry(void) {
    DWORD fonts = 0;
    LRESULT got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgowner: start\r\n");
    GetSystemMetrics(0);
    InitCommonControls();
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    SetLastError(MARK);
    got = DialogBoxParamA(GetModuleHandleA(NULL), "OUTERDLG", NULL, outer_proc, 0x5678);
    line("outer.result", (DWORD)got);
    line("outer.error", GetLastError());
    put("dlgowner: end\r\n");
    ExitProcess(42);
}
