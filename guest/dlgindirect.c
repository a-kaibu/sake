/*
 * ゲストのメモリのテンプレートから開くモーダルのダイアログ (user32 の DialogBoxIndirectParamA) を問うゲスト。
 *
 * DLGTEMPLATE と DLGTEMPLATEEX の同じ中身 (ボタンが一つの小さいダイアログ、書体は guest/sakedlg.h の試験の書体) を、
 * ふつうの番地と、直後が読めないページ (PAGE_NOACCESS) の番地に置いて開き、WM_INITDIALOG で見える状態と答え・最後の
 * エラーを書く。モジュールは NULL と実行ファイルの両方。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxIndirectParamA(HINSTANCE instance, const void *tmpl, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int max);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT void *WINAPI VirtualAlloc(void *address, DWORD size, DWORD type, DWORD protect);
IMPORT BOOL WINAPI VirtualProtect(void *address, DWORD size, DWORD protect, DWORD *old);

#define GWL_HINSTANCE (-6)
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define WM_INITDIALOG 0x0110u
#define MEM_COMMIT_RESERVE 0x3000u
#define PAGE_NOACCESS 0x01u
#define PAGE_READWRITE 0x04u
#define PAGE 0x1000u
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

#define STYLE 0x90ca08c0u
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
    text_("Sake indirect");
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

static void put_rect(const char *name, HWND hwnd, int client) {
    RECT r;
    if (client) {
        GetClientRect(hwnd, &r);
    } else {
        GetWindowRect(hwnd, &r);
    }
    put(name);
    put_hex((DWORD)(r.right - r.left));
    put("x");
    put_hex((DWORD)(r.bottom - r.top));
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    char text[64];
    HWND button;
    HINSTANCE got;
    (void)wparam;
    if (msg != WM_INITDIALOG) {
        return FALSE;
    }
    button = GetDlgItem(hwnd, 1);
    got = (HINSTANCE)GetWindowLongA(hwnd, GWL_HINSTANCE);
    put("  init param=");
    put_hex((DWORD)lparam);
    put(got == NULL ? " instance=null" : got == GetModuleHandleA(NULL) ? " instance=module" : " instance=other");
    put(" style=");
    put_hex((DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    put(" ex=");
    put_hex((DWORD)GetWindowLongA(hwnd, GWL_EXSTYLE));
    put_rect(" window=", hwnd, 0);
    put_rect(" client=", hwnd, 1);
    GetWindowTextA(hwnd, text, sizeof text);
    put(" text=");
    put(text);
    GetWindowTextA(button, text, sizeof text);
    put(" button=");
    put(text);
    put_rect(" button.window=", button, 0);
    put("\r\n");
    line("  end", (DWORD)EndDialog(hwnd, (LRESULT)lparam));
    return TRUE;
}

static void open(const char *label, HINSTANCE instance, const void *tmpl, LPARAM param) {
    LRESULT got;
    DWORD error;
    SetLastError(MARK);
    got = DialogBoxIndirectParamA(instance, tmpl, NULL, proc, param);
    error = GetLastError();
    put(label);
    put(".result=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

/* テンプレートを、直後のページが読めない番地に置く。 */
static const void *at_page_end(DWORD size) {
    unsigned char *pages = (unsigned char *)VirtualAlloc(NULL, PAGE * 2, MEM_COMMIT_RESERVE, PAGE_READWRITE);
    unsigned char *at = pages + PAGE - size * 2;
    DWORD old;
    DWORD i;
    for (i = 0; i < size; i++) {
        ((WORD *)at)[i] = words[i];
    }
    VirtualProtect(pages + PAGE, PAGE, PAGE_NOACCESS, &old);
    return at;
}

void entry(void) {
    DWORD fonts = 0;
    DWORD size;
    int extended;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgindirect: start\r\n");
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    for (extended = 0; extended < 2; extended++) {
        size = build(extended);
        line("extended", (DWORD)extended);
        line("length", size * 2);
        line("aligned", (DWORD)(size & 1));
        open("module", GetModuleHandleA(NULL), words, 1);
        open("null", NULL, words, 2);
        /* 直後が読めないページ: 長さが 4 の倍数でなければ語を一つ足して 4 の境に置く。 */
        if (size & 1) {
            words[size++] = 0;
        }
        open("page.end", GetModuleHandleA(NULL), at_page_end(size), 3);
    }
    put("dlgindirect: end\r\n");
    ExitProcess(42);
}
