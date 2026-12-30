/*
 * x64 のアプリがダイアログの項目のチェックを置いて読む関数 (CheckDlgButton・CheckRadioButton・IsDlgButtonChecked) の縦断シナリオ。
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

enum { FIRST = 21, SECOND = 22, THIRD = 23, WS_CHILD = 0x40000000, WS_VISIBLE = 0x10000000, BS_AUTOCHECKBOX = 3 };

/* 戻り値と、呼んだ後の最後のエラー。 */
static void told(const char *name, DWORD value) {
    DWORD error = GetLastError();
    line(name, value);
    line("  error", error);
    SetLastError(0x4d2);
}

static void states(HWND top) {
    told("first", IsDlgButtonChecked(top, FIRST));
    told("second", IsDlgButtonChecked(top, SECOND));
    told("third", IsDlgButtonChecked(top, THIRD));
}

void entry(void) {
    HWND top;
    int id;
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
        CreateWindowExA(0, "Button", "", WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX, 0, (id - FIRST) * 12, 80, 12, top, (void *)(unsigned long long)id, GetModuleHandleA(NULL), NULL);
    }
    SetLastError(0x4d2);
    told("check", (DWORD)CheckDlgButton(top, FIRST, 1));
    states(top);
    told("radio", (DWORD)CheckRadioButton(top, FIRST, THIRD, SECOND));
    states(top);
    told("check.missing", (DWORD)CheckDlgButton(top, 99, 1));
    told("is.missing", IsDlgButtonChecked(top, 99));
    ExitProcess(42);
}
