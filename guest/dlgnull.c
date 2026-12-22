/*
 * モジュールが NULL の DialogBoxParamA (user32)。体験版 206195984562 (WinRAR の自己解凍書庫) は、STARTDLG の WM_INITDIALOG の
 * 中で LICENSEDLG を DialogBoxParamA(NULL, …) で開く。
 *
 * 持ち主の無いダイアログと持ち主のあるダイアログをモジュール NULL と実行ファイルの両方で開き、ダイアログと子のボタンの
 * GWL_HINSTANCE が 0 か実行ファイルか、答えと最後のエラーを書く。雛形の無い名前も問う。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define GWL_HINSTANCE (-6)
#define WM_INITDIALOG 0x0110u
#define MARK 1234u

static void put_instance(const char *name, HWND hwnd) {
    HINSTANCE got = (HINSTANCE)GetWindowLongA(hwnd, GWL_HINSTANCE);
    put(name);
    put(got == NULL ? "=null" : got == GetModuleHandleA(NULL) ? "=module" : "=other");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

static void open(const char *label, HINSTANCE instance, const char *name, HWND owner, LPARAM param) {
    LRESULT got;
    DWORD error;
    SetLastError(MARK);
    got = DialogBoxParamA(instance, name, owner, proc, param);
    error = GetLastError();
    put(label);
    put(".result=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    (void)wparam;
    if (msg != WM_INITDIALOG) {
        return FALSE;
    }
    put("  init param=");
    put_hex((DWORD)lparam);
    put_instance(" dialog", hwnd);
    put_instance(" button", GetDlgItem(hwnd, 1));
    put("\r\n");
    if (lparam == 1) {
        open("null.owned", NULL, "SMALLDLG", hwnd, 2);
        open("module.owned", GetModuleHandleA(NULL), "SMALLDLG", hwnd, 3);
        open("null.missing", NULL, "NODIALOG", hwnd, 4);
    }
    line("  end", (DWORD)EndDialog(hwnd, (LRESULT)lparam));
    return TRUE;
}

void entry(void) {
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgnull: start\r\n");
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    open("null.outer", NULL, "SMALLDLG", NULL, 1);
    open("module.outer", GetModuleHandleA(NULL), "SMALLDLG", NULL, 1);
    put("dlgnull: end\r\n");
    ExitProcess(42);
}
