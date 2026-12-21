/*
 * 子のウィンドウへの SetMenu (体験版 206195984562 の WinRAR の自己解凍書庫は、ダイアログの中の見える複数行の Edit (番号 103) へ
 * SetMenu を呼ぶ)。guest/childmenu.rc の CHILDDLG (oncedialog の ONCEDLG と同じ様式) の WM_INITDIALOG の中で、見える Edit
 * (103) と隠れた Edit (106) のそれぞれへ NULL・資源のメニュー・メニューでない値 (0x1234) で SetMenu を呼ぶ。答え・最後のエラー
 * (呼ぶ前に 1234)・その間にダイアログの手続きが受けたメッセージの数と最初の 4 つ・後の GetMenu が渡したメニューと同じかを書く。
 * 最後に子の GetMenu の値をそのまま書く。書体は guest/sakedlg.h の試験の書体。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND dialog, int id);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT HMENU WINAPI GetMenu(HWND hwnd);

#define WM_INITDIALOG 0x0110u
#define MARK 1234u

static DWORD count;
static UINT seen[4];
static int logging;
static HMENU menu;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void set_menu(const char *name, HWND window, HMENU handle) {
    BOOL done;
    DWORD error;
    DWORD i;
    count = 0;
    logging = 1;
    SetLastError(MARK);
    done = SetMenu(window, handle);
    error = GetLastError();
    logging = 0;
    put_value(name, (DWORD)done);
    put_value(" error", error);
    put_value(" messages", count);
    for (i = 0; i < count && i < 4; i++) {
        put(" ");
        put_hex(seen[i]);
    }
    put_value(" menu", (DWORD)(GetMenu(window) == handle));
    put("\r\n");
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    (void)wparam;
    (void)lparam;
    if (logging) {
        if (count < 4) {
            seen[count] = msg;
        }
        count++;
    }
    if (msg == WM_INITDIALOG) {
        HWND shown = GetDlgItem(hwnd, 103);
        HWND hidden = GetDlgItem(hwnd, 106);
        set_menu("shown.null", shown, NULL);
        set_menu("shown.menu", shown, menu);
        set_menu("shown.bad", shown, (HMENU)0x1234);
        set_menu("hidden.null", hidden, NULL);
        set_menu("hidden.menu", hidden, menu);
        set_menu("hidden.bad", hidden, (HMENU)0x1234);
        put_value("dialog.menu", (DWORD)(GetMenu(hwnd) == NULL));
        put("\r\n");
        put_value("getmenu.shown", (DWORD)GetMenu(shown));
        put_value(" hidden", (DWORD)GetMenu(hidden));
        put("\r\n");
        EndDialog(hwnd, 5);
        return TRUE;
    }
    return FALSE;
}

void entry(void) {
    HINSTANCE module;
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childmenu: start\r\n");
    module = GetModuleHandleA(NULL);
    put_value("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    put("\r\n");
    menu = LoadMenuA(module, "SAKEBAR");
    put_value("menu", (DWORD)(menu != NULL));
    put("\r\n");
    put_value("result", (DWORD)DialogBoxParamA(module, "CHILDDLG", NULL, dialog_proc, 0));
    put("\r\n");
    put("childmenu: end\r\n");
    ExitProcess(42);
}
