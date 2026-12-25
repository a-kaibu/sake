/*
 * ダイアログの項目の数とチェック (user32 の SetDlgItemInt・GetDlgItemInt・CheckDlgButton・CheckRadioButton・
 * IsDlgButtonChecked) の答えと最後のエラーと、項目の手続きに届くメッセージ。
 * 項目はダイアログでない親の子に置く。CheckRadioButton の相手はチェックボックス (BM_SETCHECK を受けるのは同じ)。
 */
#include "wintree.h"

IMPORT BOOL WINAPI SetDlgItemInt(HWND hwnd, int id, DWORD value, BOOL is_signed);
IMPORT DWORD WINAPI GetDlgItemInt(HWND hwnd, int id, BOOL *translated, BOOL is_signed);
IMPORT BOOL WINAPI CheckDlgButton(HWND hwnd, int id, DWORD check);
IMPORT BOOL WINAPI CheckRadioButton(HWND hwnd, int first, int last, int check);
IMPORT DWORD WINAPI IsDlgButtonChecked(HWND hwnd, int id);
IMPORT LONG WINAPI SetWindowLongA(HWND hwnd, int index, LONG value);
IMPORT LRESULT WINAPI CallWindowProcA(LONG proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, const char *text);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *buffer, int size);

enum { EDIT = 10, CHECK = 20, FIRST = 21, SECOND_RADIO = 22, THIRD = 23, LABEL = 30, COUNTED = 40 };

static LONG previous[COUNTED];
static int heard_messages;

static void said(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static LRESULT WINAPI item_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    int id = GetDlgCtrlID(hwnd);
    if (heard_messages && (msg == 0x000C || msg == 0x000D || msg == 0x000E || msg == 0x00F0 || msg == 0x00F1)) {
        put("  heard id=");
        put_hex((DWORD)id);
        put(" message=");
        put_hex(msg);
        put(" wparam=");
        put_hex((DWORD)wparam);
        put("\r\n");
    }
    return CallWindowProcA(previous[id], hwnd, msg, wparam, lparam);
}

static void child(HWND parent, const char *class_name, int id, DWORD style) {
    HWND item = CreateWindowExA(0, class_name, "", WS_CHILD | WS_VISIBLE | style, 0, (id - 10) * 12, 80, 12, parent, (HMENU)id, GetModuleHandleA(NULL), NULL);
    previous[id] = SetWindowLongA(item, -4, (LONG)item_proc);
}

static void parsed(HWND top, const char *text) {
    int is_signed;
    put("text [");
    put(text);
    put("]\r\n");
    SetWindowTextA(GetDlgItem(top, EDIT), text);
    for (is_signed = 0; is_signed < 2; is_signed++) {
        BOOL translated = 7;
        SetLastError(MARK);
        said(is_signed ? "  signed" : "  unsigned", GetDlgItemInt(top, EDIT, &translated, is_signed));
        said("    translated", (DWORD)translated);
    }
}

static void written(HWND top, DWORD value, BOOL is_signed) {
    char buffer[32];
    SetLastError(MARK);
    said("set_int", (DWORD)SetDlgItemInt(top, EDIT, value, is_signed));
    buffer[0] = 0;
    GetWindowTextA(GetDlgItem(top, EDIT), buffer, sizeof buffer);
    put("  [");
    put(buffer);
    put("]\r\n");
}

static void states(HWND top) {
    int id;
    put("  states");
    heard_messages = 0;
    for (id = CHECK; id <= THIRD; id++) {
        put(" ");
        put_hex(IsDlgButtonChecked(top, id));
    }
    put("\r\n");
    heard_messages = 1;
}

static void check(HWND top, int id, DWORD value) {
    SetLastError(MARK);
    said("check", (DWORD)CheckDlgButton(top, id, value));
    states(top);
}

static void radio(HWND top, int first, int last, int chosen) {
    SetLastError(MARK);
    said("radio", (DWORD)CheckRadioButton(top, first, last, chosen));
    states(top);
}

void entry(void) {
    static const char *const texts[] = {
        "123", "0012", "  42", "\t3", "1 ", "+5", "-7", "--1", "- 1", "12abc", "abc", "", " ", "-", "2147483647", "2147483648",
        "-2147483648", "-2147483649", "4294967295", "4294967296", "99999999999", "-2147483647", "-0", "---1", "-+1", "1-2", "  -5",
        "12 34", "2147483647x", "00000000000000000001", "-4294967295",
    };
    HWND top;
    unsigned int i;
    BOOL translated;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    top = tree[TOP];
    child(top, "Edit", EDIT, 0);
    child(top, "Button", CHECK, 3);
    child(top, "Button", FIRST, 2);
    child(top, "Button", THIRD, 2);
    child(top, "Button", SECOND_RADIO, 2);
    child(top, "Static", LABEL, 0);
    put("dlgitem: start\r\n");
    for (i = 0; i < sizeof texts / sizeof texts[0]; i++) {
        parsed(top, texts[i]);
    }
    heard_messages = 1;
    put("heard\r\n");
    SetWindowTextA(GetDlgItem(top, EDIT), "31");
    SetLastError(MARK);
    said("plain", GetDlgItemInt(top, EDIT, NULL, 0));
    written(top, 0, 0);
    written(top, 5, 1);
    written(top, 0xFFFFFFFFu, 0);
    written(top, 0xFFFFFFFFu, 1);
    written(top, 0x80000000u, 1);
    translated = 7;
    SetLastError(MARK);
    said("int.missing", GetDlgItemInt(top, 99, &translated, 0));
    said("  translated", (DWORD)translated);
    translated = 7;
    SetLastError(MARK);
    said("int.gone", GetDlgItemInt(tree[GONE], EDIT, &translated, 0));
    said("  translated", (DWORD)translated);
    SetLastError(MARK);
    said("set.missing", (DWORD)SetDlgItemInt(top, 99, 1, 0));
    SetLastError(MARK);
    said("set.gone", (DWORD)SetDlgItemInt(tree[GONE], EDIT, 1, 0));
    check(top, CHECK, 1);
    check(top, CHECK, 0);
    check(top, CHECK, 1);
    check(top, FIRST, 1);
    check(top, 99, 1);
    check(top, LABEL, 1);
    SetLastError(MARK);
    said("check.gone", (DWORD)CheckDlgButton(tree[GONE], CHECK, 1));
    SetLastError(MARK);
    said("is.missing", IsDlgButtonChecked(top, 99));
    SetLastError(MARK);
    said("is.label", IsDlgButtonChecked(top, LABEL));
    SetLastError(MARK);
    said("is.gone", IsDlgButtonChecked(tree[GONE], CHECK));
    radio(top, FIRST, THIRD, SECOND_RADIO);
    radio(top, FIRST, THIRD, THIRD);
    radio(top, FIRST, THIRD, 99);
    radio(top, THIRD, FIRST, SECOND_RADIO);
    radio(top, CHECK, THIRD + 2, FIRST);
    radio(top, 98, 99, 98);
    SetLastError(MARK);
    said("radio.gone", (DWORD)CheckRadioButton(tree[GONE], FIRST, THIRD, FIRST));
    put("dlgitem: end\r\n");
    ExitProcess(42);
}
