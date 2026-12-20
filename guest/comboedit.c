/*
 * ComboBox の中の Edit (体験版 206195984562 の WinRAR の自己解凍書庫は、riched32.dll を読み込んだ後のダイアログ STARTDLG の
 * CBS_DROPDOWN の ComboBox (101) を GetClassNameA で "EDIT" でないと見て FindWindowExA(ComboBox, NULL, "EDIT", NULL) で中の Edit を
 * 探し、shlwapi の SHAutoComplete(Edit, SHACF_FILESYS_ONLY) を COM を初期化せずに呼ぶ)。体験版と同じ DLL を import し、riched32.dll を
 * 読み込んでから guest/comboedit.rc の COMBODLG を開き、WM_INITDIALOG の中で:
 * - FindWindowExA のいくつかの問い (ComboBox の中の "EDIT"・クラス NULL・Edit の次・題 ""、ダイアログの中の "EDIT"・"ComboBox") の
 *   答え (どのウィンドウか)、最後のエラー (呼ぶ前に 1234)、その間にダイアログの手続きが受けたメッセージの数
 * - 中の Edit の番号・親・クラスの名前・様式・拡張様式・ComboBox の中の位置・大きさ・題の長さ
 * - SHAutoComplete の答え・最後のエラー・その間にダイアログが受けたメッセージの数と最初の 8 つ・Edit の手続きが前と同じか・
 *   後に読み込まれている DLL
 * を書く。書体は guest/sakedlg.h の試験の書体。import する関数のうち呼ばないものは、番地を volatile の変数に書いて import を残す。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
typedef LONG(WINAPI *AUTOCOMPLETE)(HWND, DWORD);

typedef struct {
    DWORD size;
    DWORD classes;
} InitEx;

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND dialog, int id);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HINSTANCE module, LPCSTR name);
IMPORT HWND WINAPI FindWindowExA(HWND parent, HWND after, LPCSTR class_name, LPCSTR title);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT int WINAPI GetWindowTextLengthA(HWND hwnd);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI MapWindowPoints(HWND from, HWND to, POINT *points, UINT count);
IMPORT BOOL WINAPI InitCommonControlsEx(const InitEx *init);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT DWORD WINAPI CommDlgExtendedError(void);
IMPORT HANDLE WINAPI GetStockObject(int object);
IMPORT BOOL WINAPI SHGetSpecialFolderPathA(HANDLE owner, char *path, int folder, BOOL create);
IMPORT void WINAPI CoUninitialize(void);

#define WM_INITDIALOG 0x0110u
#define WM_GETOBJECT 0x003Du
#define WM_GETICON 0x007Fu
#define GWL_WNDPROC (-4)
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define MARK 1234u
#define MOST 8u

/* import を残すための番地 (書くだけで呼ばない)。 */
static void *volatile keep[5];

static DWORD dialog_count;
static UINT dialog_seen[MOST];
static int logging;
static HWND combo;
static HWND inner;
static HWND dialog;
static HWND multi;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void seen_list(const char *name, DWORD count, const UINT *seen) {
    DWORD i;
    put_value(name, count);
    for (i = 0; i < count && i < MOST; i++) {
        put(" ");
        put_hex(seen[i]);
    }
}

/* ウィンドウを名前で書く (ハンドルの値は実行ごとに違う)。 */
static const char *which(HWND window) {
    if (window == NULL) {
        return "null";
    }
    if (window == inner) {
        return "inner";
    }
    if (window == combo) {
        return "combo";
    }
    if (window == multi) {
        return "edit103";
    }
    if (window == dialog) {
        return "dialog";
    }
    return "other";
}

static void find(const char *name, HWND parent, HWND after, LPCSTR class_name, LPCSTR title) {
    HWND found;
    DWORD error;
    dialog_count = 0;
    logging = 1;
    SetLastError(MARK);
    found = FindWindowExA(parent, after, class_name, title);
    error = GetLastError();
    logging = 0;
    put(name);
    put("=");
    put(which(found));
    put_value(" error", error);
    put_value(" messages", dialog_count);
    put("\r\n");
}

static void known_modules(void) {
    static const char *const names[] = {
        "advapi32.dll", "clbcatq.dll", "combase.dll", "comdlg32.dll", "coml2.dll", "difxapi.dll", "gdi32.dll", "gdi32full.dll",
        "gdiplus.dll", "imagehlp.dll", "imm32.dll", "kernel32.dll", "kernelbase.dll", "msctf.dll", "msvcp_win.dll",
        "normaliz.dll", "nsi.dll", "ntdll.dll", "ole32.dll", "oleaut32.dll", "psapi.dll", "rpcrt4.dll", "sechost.dll",
        "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "user32.dll", "win32u.dll", "wldap32.dll",
        "ws2_32.dll", "wow64.dll", "usp10.dll", "msls31.dll", "comctl32.dll", "uxtheme.dll", "riched20.dll", "msftedit.dll",
        "browseui.dll", "ieframe.dll", "shdocvw.dll", "propsys.dll", "windows.storage.dll",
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

static void inner_shape(void) {
    RECT r;
    RECT c;
    char name[32];
    put_value("inner.id", (DWORD)GetDlgCtrlID(inner));
    put(" parent=");
    put(which(GetParent(inner)));
    put_value(" style", (DWORD)GetWindowLongA(inner, GWL_STYLE));
    put_value(" exstyle", (DWORD)GetWindowLongA(inner, GWL_EXSTYLE));
    put_value(" length", (DWORD)GetWindowTextLengthA(inner));
    put("\r\n");
    GetClassNameA(inner, name, sizeof name);
    put("inner.class=");
    put(name);
    put("\r\n");
    GetWindowRect(inner, &r);
    MapWindowPoints(NULL, combo, (POINT *)&r, 2);
    GetClientRect(inner, &c);
    put_value("inner.left", (DWORD)r.left);
    put_value(" top", (DWORD)r.top);
    put_value(" right", (DWORD)r.right);
    put_value(" bottom", (DWORD)r.bottom);
    put_value(" client.right", (DWORD)c.right);
    put_value(" client.bottom", (DWORD)c.bottom);
    put("\r\n");
}

static void auto_complete(void) {
    AUTOCOMPLETE call;
    HINSTANCE shlwapi = GetModuleHandleA("shlwapi.dll");
    LONG answer;
    LONG proc;
    DWORD error;
    put_value("shlwapi", (DWORD)(shlwapi != NULL));
    put("\r\n");
    if (shlwapi == NULL) {
        shlwapi = LoadLibraryA("shlwapi.dll");
    }
    call = (AUTOCOMPLETE)GetProcAddress(shlwapi, "SHAutoComplete");
    proc = GetWindowLongA(inner, GWL_WNDPROC);
    dialog_count = 0;
    logging = 1;
    SetLastError(MARK);
    answer = call(inner, 0x10);
    error = GetLastError();
    logging = 0;
    put_value("autocomplete", (DWORD)answer);
    put_value(" error", error);
    put("\r\n");
    seen_list("autocomplete.dialog", dialog_count, dialog_seen);
    put("\r\n");
    put_value("autocomplete.proc_same", (DWORD)(GetWindowLongA(inner, GWL_WNDPROC) == proc));
    put("\r\n");
    known_modules();
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    (void)wparam;
    (void)lparam;
    if (logging && msg != WM_GETOBJECT && msg != WM_GETICON) {
        if (dialog_count < MOST) {
            dialog_seen[dialog_count] = msg;
        }
        dialog_count++;
    }
    if (msg == WM_INITDIALOG) {
        char name[32];
        dialog = hwnd;
        combo = GetDlgItem(hwnd, 101);
        multi = GetDlgItem(hwnd, 103);
        GetClassNameA(combo, name, sizeof name);
        put("combo.class=");
        put(name);
        put("\r\n");
        inner = FindWindowExA(combo, NULL, "EDIT", NULL);
        find("find.combo.edit", combo, NULL, "EDIT", NULL);
        find("find.combo.any", combo, NULL, NULL, NULL);
        find("find.combo.after", combo, inner, NULL, NULL);
        find("find.combo.title", combo, NULL, NULL, "");
        find("find.combo.static", combo, NULL, "Static", NULL);
        find("find.dialog.edit", hwnd, NULL, "EDIT", NULL);
        find("find.dialog.combo", hwnd, NULL, "ComboBox", NULL);
        if (inner == NULL) {
            EndDialog(hwnd, 4);
            return TRUE;
        }
        inner_shape();
        auto_complete();
        EndDialog(hwnd, 5);
        return TRUE;
    }
    return FALSE;
}

void entry(void) {
    InitEx init;
    DWORD fonts = 0;
    HINSTANCE riched;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("comboedit: start\r\n");
    keep[0] = (void *)&RegCloseKey;
    keep[1] = (void *)&CommDlgExtendedError;
    keep[2] = (void *)&GetStockObject;
    keep[3] = (void *)&SHGetSpecialFolderPathA;
    keep[4] = (void *)&CoUninitialize;
    init.size = sizeof init;
    init.classes = 0xff;
    put_value("init", (DWORD)InitCommonControlsEx(&init));
    put("\r\n");
    riched = LoadLibraryA("riched32.dll");
    put_value("load.riched32", (DWORD)(riched != NULL));
    put("\r\n");
    AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts);
    put_value("dialog", (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), "COMBODLG", NULL, dialog_proc, 0));
    put("\r\n");
    put("comboedit: end\r\n");
    ExitProcess(42);
}
