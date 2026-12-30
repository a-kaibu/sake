/*
 * x64 のアプリがダイアログの項目を取り (GetDlgItem・GetNextDlgTabItem)、チェックを置いて読み (CheckDlgButton・CheckRadioButton・
 * IsDlgButtonChecked)、単位を問い矩形を画素にする (GetDialogBaseUnits・MapDialogRect)、
 * 無いウィンドウのダイアログを終える (EndDialog)、無い番号の
 * 項目の文字列を置いて読む (SetDlgItemTextW・GetDlgItemTextW)、
 * 番号の項目へメッセージを送り (SendDlgItemMessageA・W)、
 * メッセージをダイアログの扱いに渡す (IsDialogMessageA・W) 縦断シナリオ。
 * 項目はダイアログでない、ゲストのクラスの親の子のチェックボックス。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、実行のたびに変わる値 (ハンドル) を含めない。
 */
#include "out.h"

typedef void *HWND;
typedef unsigned long long (WINAPI *WNDPROC)(HWND, unsigned int, unsigned long long, long long);
typedef struct {
    unsigned int style;
    WNDPROC proc;
    int class_extra, window_extra;
    void *instance, *icon, *cursor, *background;
    const char *menu, *name;
} WNDCLASSA;

IMPORT unsigned short WINAPI RegisterClassA(const WNDCLASSA *wc);
IMPORT unsigned long long WINAPI DefWindowProcA(HWND hwnd, unsigned int msg, unsigned long long wparam, long long lparam);

IMPORT HWND WINAPI CreateWindowExA(DWORD ex, const char *cls, const char *title, DWORD style, int x, int y, int w, int h, HWND parent, void *menu, void *instance, void *param);
IMPORT void *WINAPI GetModuleHandleA(const char *name);
IMPORT BOOL WINAPI CheckDlgButton(HWND hwnd, int id, DWORD check);
IMPORT BOOL WINAPI CheckRadioButton(HWND hwnd, int first, int last, int check);
IMPORT DWORD WINAPI IsDlgButtonChecked(HWND hwnd, int id);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI GetNextDlgTabItem(HWND dialog, HWND control, BOOL previous);
IMPORT DWORD WINAPI GetDialogBaseUnits(void);
IMPORT BOOL WINAPI MapDialogRect(HWND dialog, int *rect);
IMPORT BOOL WINAPI EndDialog(HWND dialog, unsigned long long result);
IMPORT BOOL WINAPI SetDlgItemTextW(HWND dialog, int id, const unsigned short *text);
IMPORT unsigned int WINAPI GetDlgItemTextW(HWND dialog, int id, unsigned short *text, int room);
IMPORT long long WINAPI SendDlgItemMessageA(HWND dialog, int id, unsigned int msg, unsigned long long wparam, long long lparam);
IMPORT long long WINAPI SendDlgItemMessageW(HWND dialog, int id, unsigned int msg, unsigned long long wparam, long long lparam);

IMPORT BOOL WINAPI IsDialogMessageA(HWND dialog, const void *msg);
IMPORT BOOL WINAPI IsDialogMessageW(HWND dialog, const void *msg);

typedef struct {
    HWND hwnd;
    unsigned int message;
    unsigned long long wparam;
    long long lparam;
    DWORD time;
    int x, y;
} MSG;

enum { FIRST = 21, SECOND = 22, THIRD = 23, WS_CHILD = 0x40000000, WS_VISIBLE = 0x10000000, BS_AUTOCHECKBOX = 3, WS_TABSTOP = 0x00010000, BM_GETCHECK = 0xF0 };

/* 戻り値と、呼んだ後の最後のエラー。 */
static void told(const char *name, DWORD value) {
    DWORD error = GetLastError();
    line(name, value);
    line("  error", error);
    SetLastError(0x4d2);
}

/* 項目の番号 (FIRST〜THIRD)。項目でなければ 0。 */
static DWORD number(HWND top, HWND control) {
    int id;
    for (id = FIRST; id <= THIRD; id++) {
        if (control == GetDlgItem(top, id)) {
            return (DWORD)id;
        }
    }
    return 0;
}

/* タブ順の次と前の項目。 */
static void tabs(HWND top) {
    told("next.dialog", number(top, GetNextDlgTabItem(top, NULL, 0)));
    told("next.first", number(top, GetNextDlgTabItem(top, GetDlgItem(top, FIRST), 0)));
    told("previous.first", number(top, GetNextDlgTabItem(top, GetDlgItem(top, FIRST), 1)));
    told("item.missing", GetDlgItem(top, 99) != NULL);
}

/* 宛先 to の WM_NULL をダイアログの扱いに渡す。 */
static void handled(const char *name, HWND top, HWND to) {
    MSG msg;
    msg.hwnd = to;
    msg.message = 0;
    msg.wparam = 0;
    msg.lparam = 0;
    msg.time = 0;
    msg.x = 0;
    msg.y = 0;
    told(name, (DWORD)IsDialogMessageA(top, &msg));
    told("  w", (DWORD)IsDialogMessageW(top, &msg));
}

static void states(HWND top) {
    told("first", IsDlgButtonChecked(top, FIRST));
    told("second", IsDlgButtonChecked(top, SECOND));
    told("third", IsDlgButtonChecked(top, THIRD));
}

void entry(void) {
    HWND top;
    int id;
    int rect[4] = {4, 8, 16, 32};
    static const unsigned short text[2] = {65, 0};
    unsigned short buffer[4] = {66, 66, 66, 66};
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu = NULL;
    wc.name = "sake.x64dlgcheck";
    RegisterClassA(&wc);
    top = CreateWindowExA(0, "sake.x64dlgcheck", "", 0, 0, 0, 100, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    for (id = FIRST; id <= THIRD; id++) {
        CreateWindowExA(0, "Button", "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 0, (id - FIRST) * 12, 80, 12, top, (void *)(unsigned long long)id, GetModuleHandleA(NULL), NULL);
    }
    SetLastError(0x4d2);
    told("check", (DWORD)CheckDlgButton(top, FIRST, 1));
    states(top);
    told("radio", (DWORD)CheckRadioButton(top, FIRST, THIRD, SECOND));
    states(top);
    told("check.missing", (DWORD)CheckDlgButton(top, 99, 1));
    told("is.missing", IsDlgButtonChecked(top, 99));
    tabs(top);
    told("units", GetDialogBaseUnits());
    told("map.missing", (DWORD)MapDialogRect(NULL, rect));
    line("  left", (DWORD)rect[0]);
    told("end.missing", (DWORD)EndDialog(NULL, 1));
    told("set.text.missing", (DWORD)SetDlgItemTextW(top, 99, text));
    told("get.text.missing", GetDlgItemTextW(top, 99, buffer, 4));
    line("  first", buffer[0]);
    told("send.a", (DWORD)SendDlgItemMessageA(top, SECOND, BM_GETCHECK, 0, 0));
    told("send.a.missing", (DWORD)SendDlgItemMessageA(top, 99, BM_GETCHECK, 0, 0));
    told("send.w", (DWORD)SendDlgItemMessageW(top, SECOND, BM_GETCHECK, 0, 0));
    told("send.w.missing", (DWORD)SendDlgItemMessageW(top, 99, BM_GETCHECK, 0, 0));
    handled("dialog.none", top, NULL);
    handled("dialog.self", top, top);
    ExitProcess(42);
}
