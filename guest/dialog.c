/*
 * モーダルのダイアログ (user32 の DialogBoxParamA・EndDialog・ダイアログの項目の関数) を問うゲスト。WinRAR の自己解凍
 * 書庫 (体験版 206195984562) は STARTDLG を DialogBoxParamA で出し、WM_INITDIALOG で項目の文字・画像・コンボ
 * ボックスを整えてから利用者の押下を待つ。guest/dialog.rc の PROBEDLG は STARTDLG と同じ並び (書体だけ試験の書体
 * SakeDlg Probe 8) で、次のように出す:
 *
 * WM_INITDIALOG の中で状態 (ダイアログと子の位置・様式・クラス・文字・WM_GETDLGCODE・フォーカス・既定の押しボタン・
 * 項目の関数の答え) を書き、その場で EndDialog を二度呼ぶ (表示しないまま閉じる)。
 *
 * ダイアログの手続きが受けたメッセージを全て順に書く。ハンドル (HWND・HDC・HFONT) とポインタは環境で変わるので、
 * ダイアログ・子 (項目の番号)・0・それ以外 (big) に、登録したメッセージの番号 (0xC000 から、環境で変わる) は registered に置き換える。書体は
 * guest/sakedlg.h の試験の書体 (系の書体に頼らない)。無い資源の名前の DialogBoxParamA も問う。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef void *HDC;
typedef void *HFONT;

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT BOOL WINAPI SetDlgItemTextA(HWND hwnd, int id, LPCSTR text);
IMPORT UINT WINAPI GetDlgItemTextA(HWND hwnd, int id, char *text, int max);
IMPORT LRESULT WINAPI SendDlgItemMessageA(HWND hwnd, int id, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI MapDialogRect(HWND hwnd, RECT *rect);
IMPORT LONG WINAPI GetDialogBaseUnits(void);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI MapWindowPoints(HWND from, HWND to, POINT *points, UINT count);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int max);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *value, UINT ini);
IMPORT int WINAPI GetObjectA(void *object, int size, void *out);
IMPORT void WINAPI InitCommonControls(void);
IMPORT void *WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT void *WINAPI SelectObject(HDC dc, void *object);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, POINT *size);
IMPORT int WINAPI GetTextFaceA(HDC dc, int max, char *face);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT BOOL WINAPI DeleteObject(void *object);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT void *WINAPI LoadBitmapA(HINSTANCE instance, LPCSTR name);

#define GW_HWNDNEXT 2u
#define GW_CHILD 5u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define GWL_ID (-12)
#define DWL_MSGRESULT 0
#define DWL_USER 8
#define WM_SETFONT 0x0030u
#define WM_GETFONT 0x0031u
#define WM_INITDIALOG 0x0110u
#define WM_GETDLGCODE 0x0087u
#define DM_GETDEFID 0x0400u
#define CB_GETCOUNT 0x0146u
#define CB_ADDSTRING 0x0143u
#define STM_SETIMAGE 0x0172u
#define STM_GETIMAGE 0x0173u
#define PBM_SETPOS 0x0402u
#define PBM_GETPOS 0x0408u
#define SPI_GETWORKAREA 0x0030u
#define IDOK 1
#define MARK 1234u

static HWND dialog;
static HFONT dialog_font;
static int edges;
static int count;

/* ハンドルかポインタの語の名前: ダイアログ・子 (c<番号>)・0・値の小さい語はそのまま・それ以外は big。 */
static void word(DWORD value) {
    HWND hwnd = (HWND)value;
    if (value == 0) {
        put("0");
    } else if (dialog != NULL && hwnd == dialog) {
        put("dlg");
    } else if (dialog != NULL && value > 0xFFFFu && IsWindow(hwnd) && GetParent(hwnd) == dialog) {
        put("c");
        put_hex((DWORD)GetDlgCtrlID(hwnd));
    } else if (value >= 0xC000u && value <= 0xFFFFu) {
        put("reg");
    } else if (value <= 0xFFFFu) {
        put_hex(value);
    } else {
        put("big");
    }
}

static void text_of(HWND hwnd) {
    char text[64];
    int got = GetWindowTextA(hwnd, text, sizeof text);
    put(" text=");
    put_hex((DWORD)got);
    put(":");
    put(text);
}

static void rect_line(const char *name, RECT r) {
    put(name);
    put("=");
    put_hex((DWORD)r.left);
    put(",");
    put_hex((DWORD)r.top);
    put(",");
    put_hex((DWORD)r.right);
    put(",");
    put_hex((DWORD)r.bottom);
    put("\r\n");
}

/* 子の中の子 (コンボボックスの編集の欄など): クラス・番号・様式・子の中の位置・文字。 */
static void dump_inner(HWND parent) {
    HWND inner = GetWindow(parent, GW_CHILD);
    while (inner != NULL) {
        char name[64];
        RECT r;
        GetClassNameA(inner, name, sizeof name);
        put(" inner id=");
        put_hex((DWORD)GetDlgCtrlID(inner));
        put(" class=");
        put(name);
        put(" style=");
        put_hex((DWORD)GetWindowLongA(inner, GWL_STYLE));
        put(" ex=");
        put_hex((DWORD)GetWindowLongA(inner, GWL_EXSTYLE));
        GetWindowRect(inner, &r);
        MapWindowPoints(NULL, parent, (POINT *)&r, 2);
        put(" rect=");
        put_hex((DWORD)r.left);
        put(",");
        put_hex((DWORD)r.top);
        put(",");
        put_hex((DWORD)r.right);
        put(",");
        put_hex((DWORD)r.bottom);
        put(" parent=");
        put_hex((DWORD)(GetParent(inner) == parent));
        put(" code=");
        put_hex((DWORD)SendMessageA(inner, WM_GETDLGCODE, 0, 0));
        text_of(inner);
        put("\r\n");
        inner = GetWindow(inner, GW_HWNDNEXT);
    }
}

static void dump_children(HWND hwnd) {
    HWND child = GetWindow(hwnd, GW_CHILD);
    while (child != NULL) {
        char name[64];
        RECT r;
        HFONT font = (HFONT)SendMessageA(child, WM_GETFONT, 0, 0);
        GetClassNameA(child, name, sizeof name);
        put("child id=");
        put_hex((DWORD)GetDlgCtrlID(child));
        put(" class=");
        put(name);
        put(" style=");
        put_hex((DWORD)GetWindowLongA(child, GWL_STYLE));
        put(" ex=");
        put_hex((DWORD)GetWindowLongA(child, GWL_EXSTYLE));
        GetWindowRect(child, &r);
        MapWindowPoints(NULL, hwnd, (POINT *)&r, 2);
        put(" rect=");
        put_hex((DWORD)r.left);
        put(",");
        put_hex((DWORD)r.top);
        put(",");
        put_hex((DWORD)r.right);
        put(",");
        put_hex((DWORD)r.bottom);
        put(" visible=");
        put_hex((DWORD)IsWindowVisible(child));
        put(" enabled=");
        put_hex((DWORD)IsWindowEnabled(child));
        put(" code=");
        put_hex((DWORD)SendMessageA(child, WM_GETDLGCODE, 0, 0));
        put(" font=");
        put(font == NULL ? "0" : font == (HFONT)SendMessageA(hwnd, WM_GETFONT, 0, 0) ? "dlg" : "other");
        text_of(child);
        put("\r\n");
        dump_inner(child);
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

static void dump(HWND hwnd, WPARAM wparam, LPARAM lparam) {
    RECT window;
    RECT client;
    RECT work;
    RECT units;
    char logfont[60];
    char text[64];
    HFONT font;
    HWND item;
    LONG base = GetDialogBaseUnits();
    put("init.wparam=");
    word(wparam);
    put(" lparam=");
    put_hex((DWORD)lparam);
    put("\r\n");
    line("dlg.style", (DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    line("dlg.ex", (DWORD)GetWindowLongA(hwnd, GWL_EXSTYLE));
    line("dlg.id", (DWORD)GetWindowLongA(hwnd, GWL_ID));
    line("dlg.visible", (DWORD)IsWindowVisible(hwnd));
    line("dlg.parent", (DWORD)(GetParent(hwnd) != NULL));
    GetWindowRect(hwnd, &window);
    GetClientRect(hwnd, &client);
    SystemParametersInfoA(SPI_GETWORKAREA, 0, &work, 0);
    line("dlg.width", (DWORD)(window.right - window.left));
    line("dlg.height", (DWORD)(window.bottom - window.top));
    line("dlg.center_dx", (DWORD)((window.left + window.right) - (work.left + work.right)));
    line("dlg.center_dy", (DWORD)((window.top + window.bottom) - (work.top + work.bottom)));
    rect_line("dlg.client", client);
    GetClassNameA(hwnd, text, sizeof text);
    put("dlg.class=");
    put(text);
    put("\r\n");
    text_of(hwnd);
    put("\r\n");
    font = (HFONT)SendMessageA(hwnd, WM_GETFONT, 0, 0);
    dialog_font = font;
    line("font.present", (DWORD)(font != NULL));
    line("font.object", (DWORD)GetObjectA(font, sizeof logfont, logfont));
    line("font.height", *(DWORD *)&logfont[0]);
    line("font.width", *(DWORD *)&logfont[4]);
    line("font.weight", *(DWORD *)&logfont[16]);
    line("font.flags", *(DWORD *)&logfont[20]);
    line("font.precision", *(DWORD *)&logfont[24]);
    put("font.face=");
    put(&logfont[28]);
    put("\r\n");
    line("base.units", (DWORD)base);
    units.left = 0;
    units.top = 0;
    units.right = 4;
    units.bottom = 8;
    line("map.ok", (DWORD)MapDialogRect(hwnd, &units));
    rect_line("map.4x8", units);
    units.left = 6;
    units.top = 9;
    units.right = 61;
    units.bottom = 186;
    MapDialogRect(hwnd, &units);
    rect_line("map.image", units);
    dump_children(hwnd);
    put("focus=");
    word((DWORD)GetFocus());
    put("\r\n");
    line("defid", (DWORD)SendMessageA(hwnd, DM_GETDEFID, 0, 0));
    SetLastError(MARK);
    item = GetDlgItem(hwnd, 999);
    line("item.missing", (DWORD)(item != NULL));
    line("item.missing.error", GetLastError());
    put("item.ok=");
    word((DWORD)GetDlgItem(hwnd, IDOK));
    put("\r\n");
    SetLastError(MARK);
    line("settext", (DWORD)SetDlgItemTextA(hwnd, 101, "C:\\Probe"));
    line("settext.error", GetLastError());
    text[0] = 'x';
    text[1] = 0;
    line("gettext", GetDlgItemTextA(hwnd, 101, text, sizeof text));
    put("gettext.text=");
    put(text);
    put("\r\n");
    line("gettext.short", GetDlgItemTextA(hwnd, 101, text, 4));
    put("gettext.short.text=");
    put(text);
    put("\r\n");
    SetLastError(MARK);
    line("gettext.missing", GetDlgItemTextA(hwnd, 999, text, sizeof text));
    line("gettext.missing.error", GetLastError());
    line("gettext.missing.cleared", (DWORD)(unsigned char)text[0]);
    line("cb.add", (DWORD)SendDlgItemMessageA(hwnd, 101, CB_ADDSTRING, 0, (LPARAM) "one"));
    line("cb.add2", (DWORD)SendDlgItemMessageA(hwnd, 101, CB_ADDSTRING, 0, (LPARAM) "two"));
    line("cb.count", (DWORD)SendDlgItemMessageA(hwnd, 101, CB_GETCOUNT, 0, 0));
    line("pb.set", (DWORD)SendDlgItemMessageA(hwnd, 104, PBM_SETPOS, 50, 0));
    line("pb.get", (DWORD)SendDlgItemMessageA(hwnd, 104, PBM_GETPOS, 0, 0));
    SetLastError(MARK);
    line("send.missing", (DWORD)SendDlgItemMessageA(hwnd, 999, WM_GETDLGCODE, 0, 0));
    line("send.missing.error", GetLastError());
    line("enable.off", (DWORD)EnableWindow(GetDlgItem(hwnd, 102), FALSE));
    line("enable.off.again", (DWORD)EnableWindow(GetDlgItem(hwnd, 102), FALSE));
    line("enable.on", (DWORD)EnableWindow(GetDlgItem(hwnd, 102), TRUE));
    line("user", (DWORD)GetWindowLongA(hwnd, DWL_USER));
    SetLastError(MARK);
    line("settext.missing", (DWORD)SetDlgItemTextA(hwnd, 999, "x"));
    line("settext.missing.error", GetLastError());
    line("ctrlid.dlg", (DWORD)GetDlgCtrlID(hwnd));
    line("owner", (DWORD)(GetWindow(hwnd, 4) != NULL));
}

/* 像の Static (EDGEDLG の 212: SS_BITMAP、214: SS_BITMAP | SS_REALSIZEIMAGE) に資源のビットマップ (13x7) を STM_SETIMAGE で
 * 渡す: 前の像・最後のエラー・STM_GETIMAGE・作った後の長方形とクライアントの大きさ・同じ像を二度渡した答え。 */
static void images(HWND hwnd) {
    static const int ids[2] = {212, 214};
    void *bitmap = LoadBitmapA(GetModuleHandleA(NULL), (LPCSTR)1);
    int i;
    line("image.loaded", (DWORD)(bitmap != NULL));
    for (i = 0; i < 2; i++) {
        HWND child = GetDlgItem(hwnd, ids[i]);
        LRESULT got;
        RECT r;
        RECT c;
        put("image id=");
        put_hex((DWORD)ids[i]);
        SetLastError(MARK);
        got = SendDlgItemMessageA(hwnd, ids[i], STM_SETIMAGE, 0, (LPARAM)bitmap);
        put(" old=");
        word((DWORD)got);
        put(" error=");
        put_hex(GetLastError());
        got = SendDlgItemMessageA(hwnd, ids[i], STM_GETIMAGE, 0, 0);
        put(" get=");
        put_hex((DWORD)(got == (LRESULT)bitmap));
        GetWindowRect(child, &r);
        MapWindowPoints(NULL, hwnd, (POINT *)&r, 2);
        GetClientRect(child, &c);
        put(" rect=");
        put_hex((DWORD)r.left);
        put(",");
        put_hex((DWORD)r.top);
        put(",");
        put_hex((DWORD)r.right);
        put(",");
        put_hex((DWORD)r.bottom);
        put(" client=");
        put_hex((DWORD)c.right);
        put(",");
        put_hex((DWORD)c.bottom);
        got = SendDlgItemMessageA(hwnd, ids[i], STM_SETIMAGE, 0, (LPARAM)bitmap);
        put(" again=");
        put_hex((DWORD)(got == (LRESULT)bitmap));
        put(" style=");
        put_hex((DWORD)GetWindowLongA(child, GWL_STYLE));
        put("\r\n");
    }
}

/* 枠の様式の子 (EDGEDLG): 番号・様式・拡張の様式・ダイアログの中の長方形・クライアントの大きさ。 */
static void dump_edges(HWND hwnd) {
    HWND child = GetWindow(hwnd, GW_CHILD);
    while (child != NULL) {
        RECT r;
        RECT c;
        put("edge id=");
        put_hex((DWORD)GetDlgCtrlID(child));
        put(" style=");
        put_hex((DWORD)GetWindowLongA(child, GWL_STYLE));
        put(" ex=");
        put_hex((DWORD)GetWindowLongA(child, GWL_EXSTYLE));
        GetWindowRect(child, &r);
        MapWindowPoints(NULL, hwnd, (POINT *)&r, 2);
        GetClientRect(child, &c);
        put(" rect=");
        put_hex((DWORD)r.left);
        put(",");
        put_hex((DWORD)r.top);
        put(",");
        put_hex((DWORD)r.right);
        put(",");
        put_hex((DWORD)r.bottom);
        put(" client=");
        put_hex((DWORD)c.right);
        put(",");
        put_hex((DWORD)c.bottom);
        put("\r\n");
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (dialog == NULL) {
        dialog = hwnd;
    }
    if (count < 300) {
        count++;
        put("msg ");
        if (msg >= 0xC000u && msg <= 0xFFFFu) {
            put("registered");
        } else {
            put_hex(msg);
        }
        put(" ");
        word(wparam);
        put(" ");
        word((DWORD)lparam);
        if (msg == 0x46u || msg == 0x47u) {
            const DWORD *pos = (const DWORD *)lparam;
            put(" pos.hwnd=");
            word(pos[0]);
            put(" after=");
            word(pos[1]);
            put(" flags=");
            put_hex(pos[6]);
        }
        put("\r\n");
    }
    if (msg == WM_INITDIALOG && edges) {
        dump_edges(hwnd);
        images(hwnd);
        EndDialog(hwnd, 5);
        return TRUE;
    }
    if (msg == WM_INITDIALOG) {
        dump(hwnd, wparam, lparam);
        SetLastError(MARK);
        line("end", (DWORD)EndDialog(hwnd, 7));
        line("end.error", GetLastError());
        line("end.again", (DWORD)EndDialog(hwnd, 70));
        line("end.visible", (DWORD)IsWindowVisible(hwnd));
        return TRUE;
    }
    return FALSE;
}

/* 試験の書体を -11 (8 ポイント) で選んだときの名前・高さ・平均の幅と、52 の英字の幅 (ダイアログの基準の単位の元)。 */
static void measure_font(void) {
    char metrics[56];
    char face[64];
    POINT size;
    HDC dc = CreateCompatibleDC(NULL);
    void *font = CreateFontA(-11, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "SakeDlg Probe");
    void *old = SelectObject(dc, font);
    GetTextFaceA(dc, sizeof face, face);
    put("probe.face=");
    put(face);
    put("\r\n");
    GetTextMetricsA(dc, metrics);
    line("probe.height", *(DWORD *)&metrics[0]);
    line("probe.ascent", *(DWORD *)&metrics[4]);
    line("probe.average", *(DWORD *)&metrics[20]);
    GetTextExtentPoint32A(dc, "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz", 52, &size);
    line("probe.letters", (DWORD)size.x);
    SelectObject(dc, old);
    DeleteObject(font);
    DeleteDC(dc);
}

static void run(const char *name, const char *template) {
    LRESULT got;
    HWND was;
    char logfont[60];
    dialog = NULL;
    dialog_font = NULL;
    count = 0;
    put(name);
    put(": start\r\n");
    SetLastError(MARK);
    got = DialogBoxParamA(GetModuleHandleA(NULL), template, NULL, dialog_proc, 0x1234);
    was = dialog;
    dialog = NULL;
    put(name);
    put(".result=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put(" alive=");
    put_hex((DWORD)IsWindow(was));
    put("\r\n");
    if (dialog_font != NULL) {
        SetLastError(MARK);
        line("font.after", (DWORD)GetObjectA(dialog_font, sizeof logfont, logfont));
        line("font.after.error", GetLastError());
    }
}

void entry(void) {
    LRESULT got;
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dialog: start\r\n");
    /* user32 の最初の呼び出しの準備 (最初の GetSystemMetrics が最後のエラーを 0 にする) を先に済ませる。 */
    GetSystemMetrics(0);
    InitCommonControls();
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    line("font.count", fonts);
    measure_font();
    SetLastError(MARK);
    got = DialogBoxParamA(GetModuleHandleA(NULL), "NODIALOG", NULL, dialog_proc, 0);
    line("missing.result", (DWORD)got);
    line("missing.error", GetLastError());
    run("init", "PROBEDLG");
    edges = 1;
    run("edges", "EDGEDLG");
    put("dialog: end\r\n");
    ExitProcess(42);
}
