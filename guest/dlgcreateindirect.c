/*
 * ゲストのメモリのテンプレートから作るモードレスのダイアログ (user32 の CreateDialogIndirectParamA) を問うゲスト。
 *
 * DLGTEMPLATE と DLGTEMPLATEEX の同じ中身 (隠れた、ボタンが一つの小さいダイアログ、書体は guest/sakedlg.h の試験の書体) から、
 * 持ち主の無いダイアログを作り、ダイアログの手続きが受けるメッセージの順、作った後の状態、EndDialog と DestroyWindow の
 * 後の状態を書く。WM_INITDIALOG の答えは TRUE と FALSE の両方。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT HWND WINAPI CreateDialogIndirectParamA(HINSTANCE instance, const void *tmpl, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define WM_INITDIALOG 0x0110u
#define MARK 1234u

typedef unsigned short WORD;

/* 組み立て中のテンプレートの語。 */
static WORD words[256];
static DWORD used;

static void word_(WORD value) {
    words[used++] = value;
}

static void dword_(DWORD value) {
    word_((WORD)value);
    word_((WORD)(value >> 16));
}

static void text_(const char *text) {
    while (*text) {
        word_((WORD)(unsigned char)*text++);
    }
    word_(0);
}

static void units_(int x, int y, int cx, int cy) {
    word_((WORD)x);
    word_((WORD)y);
    word_((WORD)cx);
    word_((WORD)cy);
}

#define STYLE 0x80ca08c0u
#define BUTTON_STYLE 0x50010001u

/* extended が 0 なら DLGTEMPLATE、1 なら DLGTEMPLATEEX を words に組み立てて、語の数を返す。 */
static DWORD build(int extended) {
    used = 0;
    if (extended) {
        word_(1);
        word_(0xFFFF);
        dword_(0);
        dword_(0);
        dword_(STYLE);
    } else {
        dword_(STYLE);
        dword_(0);
    }
    word_(1);
    units_(5, 6, 100, 50);
    word_(0);
    word_(0);
    text_("Sake created");
    word_(8);
    if (extended) {
        word_(400);
        word_(0x0100);
    }
    text_("SakeDlg Probe");
    if (used & 1) {
        word_(0);
    }
    if (extended) {
        dword_(0);
        dword_(0);
        dword_(BUTTON_STYLE);
        units_(20, 20, 60, 14);
        dword_(1);
    } else {
        dword_(BUTTON_STYLE);
        dword_(0);
        units_(20, 20, 60, 14);
        word_(1);
    }
    word_(0xFFFF);
    word_(0x0080);
    text_("Accept");
    word_(0);
    return used;
}

static HWND dialog;
static int init_answer;
static int logged;
static int end_inside;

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

static void state(const char *label, HWND hwnd) {
    put(label);
    put(".window=");
    put_hex((DWORD)IsWindow(hwnd));
    put(" visible=");
    put_hex((DWORD)(IsWindow(hwnd) && IsWindowVisible(hwnd)));
    put(" focus=");
    word((DWORD)GetFocus());
    put(" active=");
    word((DWORD)GetActiveWindow());
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (dialog == NULL) {
        dialog = hwnd;
    }
    /* WM_GETICON と WM_GETOBJECT は他のプロセス (シェルとアクセシビリティ) が送るもので、実機の回ごとに数が変わる。
     * WM_UPDATEUISTATE は最後の入力がキーボードかで出たり出なかったりする。 */
    if (msg != 0x7Fu && msg != 0x3Du && msg != 0x128u && logged < 200) {
        logged++;
        put("  msg ");
        if (msg >= 0xC000u && msg <= 0xFFFFu) {
            put("registered");
        } else {
            put_hex(msg);
        }
        put(" ");
        word(wparam);
        put(" ");
        /* WM_ACTIVATEAPP の lParam は前面のアプリのスレッドの番号で、回ごとに違う。 */
        if (msg == 0x1Cu) {
            put("thread");
        } else {
            word((DWORD)lparam);
        }
        if (msg == 0x46u || msg == 0x47u) {
            const DWORD *pos = (const DWORD *)lparam;
            put(" flags=");
            put_hex(pos[6]);
        }
        put("\r\n");
    }
    if (msg == WM_INITDIALOG) {
        put("  init.param=");
        put_hex((DWORD)lparam);
        put("\r\n");
        if (end_inside) {
            line("  end.inside", (DWORD)EndDialog(hwnd, 5));
        }
        return init_answer;
    }
    return FALSE;
}

static void create(const char *label, const void *tmpl, int answer) {
    HWND got;
    DWORD error;
    put(label);
    put(":\r\n");
    dialog = NULL;
    init_answer = answer;
    end_inside = 0;
    logged = 0;
    SetLastError(MARK);
    got = CreateDialogIndirectParamA(GetModuleHandleA(NULL), tmpl, NULL, proc, 0x1234);
    error = GetLastError();
    put(label);
    put(".result=");
    word((DWORD)got);
    /* フォーカスを移した後の最後のエラーは Windows の言語版で違う (guest/dlgmodeless.c)。移さないときだけ書く。 */
    if (!answer) {
        put(" error=");
        put_hex(error);
    }
    put("\r\n");
    if (got == NULL) {
        return;
    }
    state(label, got);
    SetLastError(MARK);
    line("  end", (DWORD)EndDialog(got, 9));
    line("  end.error", GetLastError());
    state(label, got);
    line("  destroy", (DWORD)DestroyWindow(got));
    state(label, got);
}

void entry(void) {
    DWORD fonts = 0;
    int extended;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgcreateindirect: start\r\n");
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    for (extended = 0; extended < 2; extended++) {
        build(extended);
        line("extended", (DWORD)extended);
        create("focus", words, TRUE);
        create("nofocus", words, FALSE);
    }
    put("dlgcreateindirect: end\r\n");
    ExitProcess(42);
}
