/*
 * user32 の CreateDialogParamW と DialogBoxParamW を問うゲスト。
 *
 * 隠れたテンプレートからモードレスとモーダルのダイアログを作り、ダイアログと子が Unicode の窓か、作るときのメッセージの順、
 * SetWindowTextW でダイアログの手続きが受ける文字の語を書く。書体は guest/sakedlg.h の試験の書体。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef unsigned short WCHAR;

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT HWND WINAPI CreateDialogParamW(HINSTANCE instance, const WCHAR *name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT LRESULT WINAPI DialogBoxParamW(HINSTANCE instance, const WCHAR *name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT BOOL WINAPI IsWindowUnicode(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextW(HWND hwnd, const WCHAR *text);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define WM_INITDIALOG 0x0110u
#define WM_SETTEXT_ 0x000Cu
#define MARK 1234u

static int logged;
static int end_inside;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    /* WM_GETICON と WM_GETOBJECT は他のプロセスが送るもの、WM_UPDATEUISTATE は最後の入力で出たり出なかったりする。 */
    (void)wparam;
    if (msg != 0x7Fu && msg != 0x3Du && msg != 0x128u && logged < 100) {
        logged++;
        put("  msg ");
        put_hex(msg);
        if (msg == WM_SETTEXT_) {
            const WCHAR *text = (const WCHAR *)lparam;
            put(" first=");
            put_hex(text[0]);
            put(" second=");
            put_hex(text[1]);
        }
        put("\r\n");
    }
    if (msg == WM_INITDIALOG) {
        put("  unicode=");
        put_hex((DWORD)IsWindowUnicode(hwnd));
        put(" child.unicode=");
        put_hex((DWORD)IsWindowUnicode(GetDlgItem(hwnd, 1)));
        put("\r\n");
        if (end_inside) {
            line("  end.inside", (DWORD)EndDialog(hwnd, 5));
        }
        return TRUE;
    }
    return FALSE;
}

void entry(void) {
    static const WCHAR name[] = {'H', 'I', 'D', 'D', 'E', 'N', 'D', 'L', 'G', 0};
    static const WCHAR title[] = {'A', 'b', 0};
    DWORD fonts = 0;
    HWND dialog;
    DWORD error;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgwide: start\r\n");
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    put("modeless:\r\n");
    logged = 0;
    SetLastError(MARK);
    dialog = CreateDialogParamW(GetModuleHandleA(NULL), name, NULL, proc, 0);
    error = GetLastError();
    put("modeless.result=");
    put_hex((DWORD)(dialog != NULL));
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (dialog != NULL) {
        line("  set.wide", (DWORD)SetWindowTextW(dialog, title));
        logged = 100;
        line("  destroy", (DWORD)DestroyWindow(dialog));
    }
    put("modal:\r\n");
    logged = 0;
    end_inside = 1;
    SetLastError(MARK);
    line("modal.result", (DWORD)DialogBoxParamW(GetModuleHandleA(NULL), name, NULL, proc, 0));
    put("dlgwide: end\r\n");
    ExitProcess(42);
}
