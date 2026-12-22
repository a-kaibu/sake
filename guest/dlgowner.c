/*
 * 持ち主のあるモーダルのダイアログ (user32 の DialogBoxParamA の hWndParent)。体験版 206195984562 (WinRAR の自己解凍書庫) は、
 * まだ隠れた STARTDLG の WM_INITDIALOG の中で LICENSEDLG を STARTDLG を持ち主にして開き、使用許諾の文が無ければその
 * WM_INITDIALOG の中で EndDialog(1) して閉じる。
 *
 * 外のダイアログの WM_INITDIALOG の中で、同じ大きさの INNERDLG と小さい SMALLDLG を開き、二つの手続きが受けた全ての
 * メッセージ・持ち主と中のダイアログの有効・親・持ち主・様式・位置・答え・最後のエラーを順に書く。持ち主を子のボタンに
 * したときと、雛形が無いときも問う。
 */
#include "dlgowner.h"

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
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgowner: start\r\n");
    outer_dialog(outer_proc);
    put("dlgowner: end\r\n");
    ExitProcess(42);
}
