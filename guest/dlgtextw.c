/*
 * ダイアログの項目の W 版 (SetDlgItemTextW・GetDlgItemTextW・SendDlgItemMessageW)、FindWindowExW、
 * IsCharAlphaNumericW・IsCharUpperW・IsCharLowerW (user32)。
 *
 * 呼び出しごとに、答え、書かれた入れ物、最後のエラーを書く。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI SetDlgItemTextW(HWND hwnd, int id, const WCHAR *text);
IMPORT UINT WINAPI GetDlgItemTextW(HWND hwnd, int id, WCHAR *text, int count);
IMPORT LRESULT WINAPI SendDlgItemMessageW(HWND hwnd, int id, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HWND WINAPI FindWindowExW(HWND parent, HWND after, const WCHAR *class_name, const WCHAR *title);
IMPORT BOOL WINAPI IsCharAlphaNumericW(WCHAR c);
IMPORT BOOL WINAPI IsCharUpperW(WCHAR c);
IMPORT BOOL WINAPI IsCharLowerW(WCHAR c);
typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
IMPORT HWND WINAPI CreateDialogParamW(HINSTANCE instance, const WCHAR *name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define MARK 1234u
#define WM_SETTEXT 0x0Cu
#define WM_GETTEXT 0x0Du
#define WM_GETTEXTLENGTH 0x0Eu
#define WM_INITDIALOG 0x0110u
#define FILL 0x2222u
#define SIZE 12

static HWND parent, first, second, third;

static void error(void) {
    put(" ");
    put_hex(GetLastError());
    put("\r\n");
}

static void set(const char *what, HWND window, int id, const WCHAR *text) {
    BOOL done;
    put(what);
    SetLastError(MARK);
    done = SetDlgItemTextW(window, id, text);
    put(" = ");
    put_hex((DWORD)done);
    error();
}

static void get(const char *what, HWND window, int id, int count) {
    WCHAR text[SIZE];
    DWORD length;
    int i;
    for (i = 0; i < SIZE; i++)
        text[i] = FILL;
    put(what);
    SetLastError(MARK);
    length = GetDlgItemTextW(window, id, text, count);
    put(" = ");
    put_hex(length);
    put(" [");
    for (i = 0; i < 8; i++) {
        put(" ");
        put_hex(text[i]);
    }
    put(" ]");
    error();
}

static void send(const char *what, int id, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT value;
    put(what);
    SetLastError(MARK);
    value = SendDlgItemMessageW(parent, id, msg, wparam, lparam);
    put(" = ");
    put_hex((DWORD)value);
    error();
}

static void find(const char *what, HWND from, HWND after, const WCHAR *class_name, const WCHAR *title) {
    HWND found;
    put(what);
    SetLastError(MARK);
    found = FindWindowExW(from, after, class_name, title);
    put(found == first ? " = first" : found == second ? " = second" : found == third ? " = third" : found ? " = other" : " = null");
    error();
}

/* 全ての単位の答えを 4096 ずつの区切りのハッシュにする。 */
static void kinds(const char *what, BOOL(WINAPI *kind)(WCHAR)) {
    DWORD hash = 2166136261u, count = 0, unit;
    put(what);
    SetLastError(MARK);
    for (unit = 0; unit < 0x10000; unit++) {
        BOOL yes = kind((WCHAR)unit) != 0;
        hash = (hash ^ (DWORD)yes) * 16777619u;
        count += (DWORD)yes;
        if ((unit & 0xFFF) == 0xFFF) {
            put(" ");
            put_hex(hash);
        }
    }
    put(" count ");
    put_hex(count);
    error();
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    (void)hwnd;
    (void)wparam;
    (void)lparam;
    return msg == WM_INITDIALOG;
}

void entry(void) {
    static const WCHAR japanese[] = {0x65E5, 0x672C, 0x8A9E, 'a', 'b', 'c', 0};
    static const WCHAR plain[] = {'h', 'e', 'l', 'l', 'o', 0};
    static const WCHAR emoji[] = {0xD83D, 0xDE00, 'x', 0};
    static const WCHAR st[] = {'s', 't', 'a', 't', 'i', 'c', 0};
    static const WCHAR bt[] = {'B', 'U', 'T', 'T', 'O', 'N', 0};
    static const WCHAR ed[] = {'E', 'd', 'i', 't', 0};
    static const WCHAR two[] = {'t', 'w', 'o', 0};
    static const WCHAR upper_two[] = {'T', 'W', 'O', 0};
    static const WCHAR none[] = {0};
    static const WCHAR name[] = {'H', 'I', 'D', 'D', 'E', 'N', 'D', 'L', 'G', 0};
    WCHAR buffer[SIZE];
    DWORD i, fonts = 0;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgtextw: start\r\n");
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    parent = CreateDialogParamW(GetModuleHandleA(NULL), name, NULL, proc, 0);
    line("dialog", (DWORD)(parent != NULL));
    first = GetDlgItem(parent, 5);
    second = GetDlgItem(parent, 6);
    third = GetDlgItem(parent, 7);

    set("set.japanese", parent, 5, japanese);
    get("get.all", parent, 5, SIZE);
    get("get.four", parent, 5, 4);
    get("get.one", parent, 5, 1);
    get("get.zero", parent, 5, 0);
    set("set.emoji", parent, 6, emoji);
    get("get.emoji", parent, 6, SIZE);
    get("get.emoji.two", parent, 6, 2);
    set("set.plain", parent, 7, plain);
    get("get.plain", parent, 7, SIZE);
    set("set.null", parent, 7, 0);
    get("get.null", parent, 7, SIZE);
    set("set.noid", parent, 99, plain);
    get("get.noid", parent, 99, SIZE);
    get("get.noid.zero", parent, 99, 0);
    set("set.nowindow", 0, 5, plain);
    get("get.nowindow", 0, 5, SIZE);
    set("set.back", parent, 7, two);

    send("send.length", 5, WM_GETTEXTLENGTH, 0, 0);
    for (i = 0; i < SIZE; i++)
        buffer[i] = FILL;
    send("send.text", 5, WM_GETTEXT, SIZE, (LPARAM)buffer);
    put("send.buffer");
    for (i = 0; i < 8; i++) {
        put(" ");
        put_hex(buffer[i]);
    }
    put("\r\n");
    send("send.settext", 6, WM_SETTEXT, 0, (LPARAM)two);
    send("send.noid", 99, WM_GETTEXTLENGTH, 0, 0);

    find("find.any", parent, 0, 0, 0);
    find("find.static", parent, 0, st, 0);
    find("find.static.after", parent, first, st, 0);
    find("find.static.last", parent, third, st, 0);
    find("find.button", parent, 0, bt, 0);
    find("find.title", parent, 0, 0, two);
    find("find.title.case", parent, 0, 0, upper_two);
    find("find.class.title", parent, 0, st, two);
    find("find.edit", parent, 0, ed, 0);
    find("find.empty.title", parent, 0, 0, none);

    kinds("alnum", IsCharAlphaNumericW);
    kinds("upper", IsCharUpperW);
    kinds("lower", IsCharLowerW);
    ExitProcess(42);
}
