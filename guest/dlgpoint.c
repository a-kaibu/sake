/*
 * ダイアログの子の、点の下の子 (user32 の RealChildWindowFromPoint・ChildWindowFromPoint) と本当のクラスの名前 (RealGetWindowClassA・W)。
 * guest/dlgpoint.rc の POINTDLG は、枠 (BS_GROUPBOX) の中の押しボタンと文字、枠だけの所、重なる文字、無効のボタンと隠れたボタン、
 * Edit、ComboBox、進み具合の棒と、枠の中の枠を持つ。WM_INITDIALOG の中で、全ての項目の中央・左上と、枠だけの所を問い、項目の番号で書く。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

#define MARK 1234u

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND dialog, int id);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI MapWindowPoints(HWND from, HWND to, POINT *points, UINT count);
IMPORT HWND WINAPI ChildWindowFromPoint(HWND parent, POINT point);
IMPORT HWND WINAPI RealChildWindowFromPoint(HWND parent, POINT point);
IMPORT UINT WINAPI RealGetWindowClassA(HWND hwnd, char *text, UINT size);
IMPORT UINT WINAPI RealGetWindowClassW(HWND hwnd, unsigned short *text, UINT size);
IMPORT HWND WINAPI FindWindowExA(HWND parent, HWND after, LPCSTR class_name, LPCSTR title);
IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);

static void which(const char *name, HWND dialog, HWND got) {
    DWORD error = GetLastError();
    put(name);
    if (got == NULL) {
        put("null");
    } else if (got == dialog) {
        put("dialog");
    } else {
        put_hex((DWORD)GetDlgCtrlID(got));
    }
    put(" error=");
    put_hex(error);
}

static void probe(HWND dialog, LONG x, LONG y) {
    POINT point;
    point.x = x;
    point.y = y;
    SetLastError(MARK);
    which(" plain=", dialog, ChildWindowFromPoint(dialog, point));
    SetLastError(MARK);
    which(" real=", dialog, RealChildWindowFromPoint(dialog, point));
    put("\r\n");
}

static void kind(const char *name, HWND hwnd) {
    char text[40];
    unsigned short wide[40];
    UINT got;
    DWORD i;
    SetLastError(MARK);
    got = RealGetWindowClassA(hwnd, text, 40);
    put(name);
    put(" class=");
    put(got == 0 ? "none" : text);
    put(" length=");
    put_hex(got);
    put(" error=");
    put_hex(GetLastError());
    SetLastError(MARK);
    got = RealGetWindowClassW(hwnd, wide, 40);
    put(" wide=");
    put_hex(got);
    for (i = 0; i < got; i++) {
        put(" ");
        put_hex(wide[i]);
    }
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    int id;
    (void)wparam;
    (void)lparam;
    if (msg != 0x0110u) {
        return FALSE;
    }
    kind("dialog", hwnd);
    for (id = 101; id <= 114; id++) {
        HWND item = GetDlgItem(hwnd, id);
        RECT rect;
        GetWindowRect(item, &rect);
        MapWindowPoints(NULL, hwnd, (POINT *)&rect, 2);
        put("item ");
        put_hex((DWORD)id);
        put("\r\n  corner");
        probe(hwnd, rect.left, rect.top);
        put("  middle");
        probe(hwnd, (rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
        put("  end");
        probe(hwnd, rect.right - 1, rect.bottom - 1);
        kind("  item", item);
    }
    kind("inner", FindWindowExA(GetDlgItem(hwnd, 108), NULL, NULL, NULL));
    EndDialog(hwnd, 5);
    return TRUE;
}

void entry(void) {
    static const DWORD init[2] = {8, 0x20};
    DWORD fonts = 0;
    LRESULT result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgpoint: start\r\n");
    AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts);
    InitCommonControlsEx(init);
    result = DialogBoxParamA(GetModuleHandleA(NULL), "POINTDLG", NULL, dialog_proc, 0);
    put("result=");
    put_hex((DWORD)result);
    put("\r\ndlgpoint: end\r\n");
    ExitProcess(42);
}
