/*
 * RichEdit 1.0 (riched32.dll) の読み込みとコントロールの作成 (体験版 206195984562 の WinRAR の自己解凍書庫は riched32.dll を
 * 読み込み、ダイアログの複数行の Edit (103) を同じ所の RichEdit に替え、重ね順を Edit の後にして Edit を壊し、ダイアログの書体を
 * WM_SETFONT で渡して EM_EXLIMITTEXT で上限を 0x400000 にし、使用許諾の文章を IE の WebBrowser に出す前に隠す)。
 * 読み込みの答えと最後のエラー、一緒に読み込まれる DLL、RichEdit・RichEdit20A・RICHEDIT50W のクラスの形、体験版と同じ手順の
 * それぞれの答え・最後のエラー (呼ぶ前に 1234)・その間にダイアログの手続きが受けたメッセージの数と最初の 8 つ、作った後の
 * RichEdit の様式・大きさ・クラスの名前・書体・文字の数・上限を書く (クラスのアトムは実行ごとに違うので、在るかだけを書く)。書体は guest/sakedlg.h の試験の書体。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

typedef struct {
    UINT size;
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    HICON icon;
    HCURSOR cursor;
    HBRUSH background;
    LPCSTR menu_name;
    LPCSTR class_name;
    HICON small_icon;
} WNDCLASSEXA;

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND dialog, int id);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT ATOM WINAPI GetClassInfoExA(HINSTANCE instance, LPCSTR name, WNDCLASSEXA *info);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI MapWindowPoints(HWND from, HWND to, POINT *points, UINT count);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);

#define WM_INITDIALOG 0x0110u
#define WM_GETFONT 0x0031u
#define WM_SETFONT 0x0030u
#define WM_GETTEXTLENGTH 0x000eu
#define WM_GETOBJECT 0x003du
#define WM_GETICON 0x007fu
#define EM_EXLIMITTEXT 0x0435u
#define EM_GETLIMITTEXT 0x00d5u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define GWL_ID (-12)
#define GW_HWNDNEXT 2u
#define MARK 1234u
#define MOST 8u

static DWORD count;
static UINT seen[MOST];
static int logging;
static HINSTANCE riched;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void begin(void) {
    count = 0;
    logging = 1;
    SetLastError(MARK);
}

/* 答え・最後のエラー・受けたメッセージを一行に書く。 */
static void end(const char *name, DWORD answer) {
    DWORD error = GetLastError();
    DWORD i;
    logging = 0;
    put_value(name, answer);
    put_value(" error", error);
    put_value(" messages", count);
    for (i = 0; i < count && i < MOST; i++) {
        put(" ");
        put_hex(seen[i]);
    }
    put("\r\n");
}

static void class_info(const char *name) {
    WNDCLASSEXA info;
    ATOM found;
    info.size = sizeof info;
    SetLastError(MARK);
    found = GetClassInfoExA(NULL, name, &info);
    put("class.");
    put(name);
    put_value(" found", (DWORD)(found != 0));
    put_value(" error", GetLastError());
    if (found) {
        put_value(" style", info.style);
        put_value(" class_extra", (DWORD)info.class_extra);
        put_value(" window_extra", (DWORD)info.window_extra);
        put_value(" proc", (DWORD)(info.proc != NULL));
        put_value(" icon", (DWORD)info.icon);
        put_value(" cursor", (DWORD)(info.cursor != NULL));
        put_value(" background", (DWORD)info.background);
        put_value(" menu", (DWORD)info.menu_name);
        put_value(" riched32", (DWORD)(info.instance == riched));
        put_value(" riched20", (DWORD)(info.instance == GetModuleHandleA("riched20.dll")));
        put_value(" instance", (DWORD)(info.instance == NULL));
        put_value(" small_icon", (DWORD)info.small_icon);
        put_value(" name", (DWORD)(info.class_name == name));
    }
    put("\r\n");
}

/* riched32 を読み込んだ後に一緒に読み込まれている KnownDLLs (体験版は GetModuleHandleA("shlwapi.dll") を問う)。msvcrt は sake では
 * C のランタイムのゲストの DLL で後から読み込めないので問わない (Windows 実機では読み込まれている)。 */
static void known_modules(void) {
    static const char *const names[] = {
        "advapi32.dll", "clbcatq.dll", "combase.dll", "comdlg32.dll", "coml2.dll", "difxapi.dll", "gdi32.dll", "gdi32full.dll",
        "gdiplus.dll", "imagehlp.dll", "imm32.dll", "kernel32.dll", "kernelbase.dll", "msctf.dll", "msvcp_win.dll",
        "normaliz.dll", "nsi.dll", "ntdll.dll", "ole32.dll", "oleaut32.dll", "psapi.dll", "rpcrt4.dll", "sechost.dll",
        "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "user32.dll", "win32u.dll", "wldap32.dll",
        "ws2_32.dll", "wow64.dll", "usp10.dll", "msls31.dll", "comctl32.dll", "uxtheme.dll",
    };
    DWORD i;
    put("known");
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        put(" ");
        put(names[i]);
        put("=");
        put_hex((DWORD)(GetModuleHandleA(names[i]) != NULL));
    }
    put("\r\n");
}

static void rect_line(const char *name, HWND window, HWND parent) {
    RECT r;
    RECT c;
    GetWindowRect(window, &r);
    MapWindowPoints(NULL, parent, (POINT *)&r, 2);
    GetClientRect(window, &c);
    put(name);
    put_value(" left", (DWORD)r.left);
    put_value(" top", (DWORD)r.top);
    put_value(" right", (DWORD)r.right);
    put_value(" bottom", (DWORD)r.bottom);
    put_value(" client.right", (DWORD)c.right);
    put_value(" client.bottom", (DWORD)c.bottom);
    put("\r\n");
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    (void)wparam;
    (void)lparam;
    if (logging && msg != WM_GETOBJECT && msg != WM_GETICON) {
        if (count < MOST) {
            seen[count] = msg;
        }
        count++;
    }
    if (msg == WM_INITDIALOG) {
        HWND edit = GetDlgItem(hwnd, 103);
        HWND rich;
        HWND font;
        RECT r;
        char name[32];
        GetWindowRect(edit, &r);
        MapWindowPoints(NULL, hwnd, (POINT *)&r, 2);
        rect_line("edit", edit, hwnd);
        begin();
        end("hide.edit", (DWORD)ShowWindow(edit, 0));
        begin();
        rich = CreateWindowExA(0, "RichEdit", "", 0x50a10844, r.left, r.top, r.right - r.left + 1, r.bottom - r.top + 1, hwnd,
                               (HMENU)0x67, GetModuleHandleA(NULL), NULL);
        end("create", (DWORD)(rich != NULL));
        if (rich == NULL) {
            EndDialog(hwnd, 4);
            return TRUE;
        }
        put_value("rich.style", (DWORD)GetWindowLongA(rich, GWL_STYLE));
        put_value(" exstyle", (DWORD)GetWindowLongA(rich, GWL_EXSTYLE));
        put_value(" id", (DWORD)GetWindowLongA(rich, GWL_ID));
        put_value(" visible", (DWORD)IsWindowVisible(rich));
        put("\r\n");
        GetClassNameA(rich, name, sizeof name);
        put("rich.class=");
        put(name);
        put("\r\n");
        rect_line("rich", rich, hwnd);
        put_value("rich.font", (DWORD)(SendMessageA(rich, WM_GETFONT, 0, 0) != 0));
        put_value(" length", (DWORD)SendMessageA(rich, WM_GETTEXTLENGTH, 0, 0));
        put_value(" limit", (DWORD)SendMessageA(rich, EM_GETLIMITTEXT, 0, 0));
        put("\r\n");
        begin();
        end("order", (DWORD)SetWindowPos(rich, edit, 0, 0, 0, 0, 0x203));
        put_value("order.next_is_ok", (DWORD)(GetWindow(rich, GW_HWNDNEXT) == GetDlgItem(hwnd, 1)));
        put("\r\n");
        begin();
        end("destroy.edit", (DWORD)DestroyWindow(edit));
        begin();
        font = (HWND)SendMessageA(hwnd, WM_GETFONT, 0, 0);
        end("dialog.font", (DWORD)(font != NULL));
        begin();
        end("setfont", (DWORD)SendMessageA(rich, WM_SETFONT, (WPARAM)font, 0));
        put_value("rich.font_is_dialog", (DWORD)((HWND)SendMessageA(rich, WM_GETFONT, 0, 0) == font));
        put_value(" font", (DWORD)(SendMessageA(rich, WM_GETFONT, 0, 0) != 0));
        put("\r\n");
        begin();
        end("exlimit", (DWORD)SendMessageA(rich, EM_EXLIMITTEXT, 0, 0x400000));
        put_value("rich.limit", (DWORD)SendMessageA(rich, EM_GETLIMITTEXT, 0, 0));
        put("\r\n");
        rect_line("rich.after", rich, hwnd);
        begin();
        end("hide.rich", (DWORD)ShowWindow(rich, 0));
        put_value("rich.visible", (DWORD)IsWindowVisible(rich));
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
    put("richedit: start\r\n");
    module = GetModuleHandleA(NULL);
    put_value("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    put("\r\n");
    class_info("RichEdit");
    SetLastError(MARK);
    riched = LoadLibraryA("riched32.dll");
    put_value("load.riched32", (DWORD)(riched != NULL));
    put_value(" error", GetLastError());
    put_value(" same", (DWORD)(GetModuleHandleA("riched32.dll") == riched));
    put_value(" riched20", (DWORD)(GetModuleHandleA("riched20.dll") != NULL));
    put_value(" msftedit", (DWORD)(GetModuleHandleA("msftedit.dll") != NULL));
    put("\r\n");
    known_modules();
    class_info("RichEdit");
    class_info("RICHEDIT");
    class_info("RichEdit20A");
    class_info("RICHEDIT50W");
    put_value("result", (DWORD)DialogBoxParamA(module, "RICHDLG", NULL, dialog_proc, 0));
    put("\r\n");
    put("richedit: end\r\n");
    ExitProcess(42);
}
