/*
 * プロセスで最初の GetSystemMetrics の準備 (最後のエラーを 0 にする、guest/metricfirst.c) と最初の SM_CXSIZE の準備
 * (guest/oncesetitem.c) を、モーダルのダイアログの道筋が済ませるかの縦断シナリオ (user32)。WinRAR の自己解凍書庫
 * (体験版 206195984562) と同じ順に呼ぶ: InitCommonControls (進み具合の棒のクラス)、LoadBitmapA、DialogBoxParamA (guest/oncedialog.rc の ONCEDLG は STARTDLG と同じ
 * 様式と項目)、WM_INITDIALOG の中で GetWindowRect・GetClientRect・GetWindowTextA・SetWindowTextA、
 * それから GetSystemMetrics(SM_CXSCREEN) と GetSystemMetrics(SM_CXSIZE)。
 *
 * 各呼び出しの前に最後のエラーを 1234 にして、後の最後のエラーを書く。ダイアログの手続きは受けたメッセージの番号と、
 * 受けたときの最後のエラーを書く。続けて、子が一つの種類だけのダイアログ (と既定の押しボタン) を順に出し、WM_INITDIALOG で
 * 最後のエラーを 1234 にして EndDialog を呼ぶ (どの子の作成が手続きの受ける最後のエラーを変えるか)。書体は guest/sakedlg.h の試験の書体 (系の書体に頼らない)。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int max);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT void *WINAPI LoadBitmapA(HINSTANCE instance, LPCSTR name);
IMPORT void WINAPI InitCommonControls(void);

#define WM_INITDIALOG 0x0110u
#define SM_CXSCREEN 0
#define SM_CXSIZE 0x1E
#define MARK 1234u

static int plain;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void error_line(const char *name, DWORD value) {
    put_value(name, value);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void initialize(HWND hwnd) {
    RECT rect;
    char text[64];
    SetLastError(MARK);
    error_line("  windowrect", (DWORD)GetWindowRect(hwnd, &rect));
    SetLastError(MARK);
    error_line("  clientrect", (DWORD)GetClientRect(hwnd, &rect));
    SetLastError(MARK);
    error_line("  gettext", (DWORD)GetWindowTextA(hwnd, text, sizeof text));
    SetLastError(MARK);
    error_line("  settext", (DWORD)SetWindowTextA(hwnd, "once"));
    SetLastError(MARK);
    error_line("  first", (DWORD)GetSystemMetrics(SM_CXSCREEN));
    SetLastError(MARK);
    error_line("  size", (DWORD)GetSystemMetrics(SM_CXSIZE));
    SetLastError(MARK);
    error_line("  end", (DWORD)EndDialog(hwnd, 7));
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD entered = GetLastError();
    (void)wparam;
    (void)lparam;
    put_value("  msg", msg < 0xC000u ? msg : 0xC000u);
    put_value(" entered", entered);
    put("\r\n");
    if (msg == WM_INITDIALOG) {
        if (plain) {
            SetLastError(MARK);
            EndDialog(hwnd, 9);
        } else {
            initialize(hwnd);
        }
        return TRUE;
    }
    return FALSE;
}

static void run(HINSTANCE module, const char *name, const char *template) {
    put(name);
    put(":\r\n");
    SetLastError(MARK);
    error_line("  result", (DWORD)DialogBoxParamA(module, template, NULL, dialog_proc, 0));
}

void entry(void) {
    HINSTANCE module;
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncedialog: start\r\n");
    module = GetModuleHandleA(NULL);
    put_value("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    put("\r\n");
    InitCommonControls();
    SetLastError(MARK);
    error_line("bitmap", (DWORD)(LoadBitmapA(module, (LPCSTR)1) != NULL));
    SetLastError(MARK);
    error_line("dialog", (DWORD)DialogBoxParamA(module, "ONCEDLG", NULL, dialog_proc, 0));
    /* 準備の済んだ後: 子の種類ごとのダイアログで、手続きが受けるときの最後のエラー (どの子が何を残すか)。 */
    plain = 1;
    run(module, "button", "BUTTONDLG");
    run(module, "static", "STATICDLG");
    run(module, "label", "LABELDLG");
    run(module, "combo", "COMBODLG");
    run(module, "edit", "EDITDLG");
    run(module, "progress", "PROGRESSDLG");
    run(module, "etched", "ETCHEDDLG");
    put("oncedialog: end\r\n");
    ExitProcess(42);
}
