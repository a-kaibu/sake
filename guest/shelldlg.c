/*
 * 日本語版 Windows (932) の DS_SHELLFONT のダイアログの書体 MS Shell Dlg 2 の行の寸法と、ダイアログの大きさ (体験版 4907 の起動メニューは
 * DIALOGEX の FONT 8, "MS Shell Dlg", 400, 0, 1 の 275x108)。日本語の字は MS UI Gothic から来るので、どの大きさ (size) の
 * MS UI Gothic を何画素 (shift) 下へずらして描いたものと同じかを調べる。ダイアログは見せず、WM_INITDIALOG の中で終える。
 */
#include "out.h"
#include "gdi.h"
#include "user.h"
#include "canvas.h"

typedef struct {
    LONG height, ascent, descent, internal, external, ave, max, weight, overhang, aspect_x, aspect_y;
    unsigned char first, last, def, brk, italic, underlined, struck, pitch, charset;
} TEXTMETRICA;

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, TEXTMETRICA *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, void *size);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *s, int len);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, const char *name, HWND owner, LRESULT(WINAPI *proc)(HWND, UINT, WPARAM, LPARAM), LPARAM value);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI EndDialog(HWND dialog, LRESULT value);
IMPORT BOOL WINAPI MapDialogRect(HWND dialog, RECT *rect);

#define TRANSPARENT 1
#define WM_INITDIALOG 0x0110

/* 起動メニュー */
static const char MENU[] = "\x8b\x4e\x93\xae\x83\x81\x83\x6a\x83\x85\x81\x5b";

static CANVAS paper;

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 選んだフォントで MENU を高さ y に描いた画素の要約。 */
static DWORD drawn(int y) {
    wash(&paper, 0);
    TextOutA(paper.dc, 5, y, MENU, sizeof MENU - 1);
    return digest(&paper);
}

/* 選んだフォントの、文字 first から last までの一字ずつの幅を、一字 2 桁の 16 進で書く。 */
static void widths(const char *name, int first, int last) {
    static const char DIGITS[] = "0123456789abcdef";
    char digits[3] = {0, 0, 0};
    int code;
    put(" ");
    put(name);
    put("=");
    for (code = first; code <= last; code++) {
        char text = (char)code;
        LONG size[2] = {0, 0};
        GetTextExtentPoint32A(paper.dc, &text, 1, size);
        digits[0] = DIGITS[size[0] >> 4 & 15];
        digits[1] = DIGITS[size[0] & 15];
        put(digits);
    }
}

/* 高さ -size・太さ weight の MS UI Gothic で、picture と同じ画素になるずれを書く。無ければ偽。 */
static BOOL matched(int size, int weight, DWORD picture) {
    HGDIOBJ gothic = CreateFontA(-size, 0, 0, 0, weight, 0, 0, 0, 0x80, 0, 0, 0, 0, "MS UI Gothic");
    HGDIOBJ old = SelectObject(paper.dc, gothic);
    BOOL found = FALSE;
    int shift;
    for (shift = -8; shift <= 8 && !found; shift++) {
        if (drawn(10 + shift) == picture) {
            field("size", (DWORD)size);
            field("shift", (DWORD)shift);
            found = TRUE;
        }
    }
    SelectObject(paper.dc, old);
    DeleteObject(gothic);
    return found;
}

/* 高さ -size・太さ weight の MS Shell Dlg 2 の寸法と、英字の幅、MENU の幅と高さ、太さ 400 なら同じ画素の MS UI Gothic。 */
static void row(int size, int weight) {
    static const char LETTERS[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    HGDIOBJ font = CreateFontA(-size, 0, 0, 0, weight, 0, 0, 0, 0x80, 0, 0, 0, 0, "MS Shell Dlg 2");
    HGDIOBJ old = SelectObject(paper.dc, font);
    TEXTMETRICA metrics;
    LONG letters[2] = {0, 0};
    LONG menu[2] = {0, 0};
    DWORD picture;
    int other;
    GetTextMetricsA(paper.dc, &metrics);
    GetTextExtentPoint32A(paper.dc, LETTERS, sizeof LETTERS - 1, letters);
    GetTextExtentPoint32A(paper.dc, MENU, sizeof MENU - 1, menu);
    picture = weight == 400 ? drawn(10) : 0;
    put("row");
    field("asked", (DWORD)size);
    field("weight", (DWORD)metrics.weight);
    field("height", (DWORD)metrics.height);
    field("ascent", (DWORD)metrics.ascent);
    field("internal", (DWORD)metrics.internal);
    field("external", (DWORD)metrics.external);
    field("ave", (DWORD)metrics.ave);
    field("max", (DWORD)metrics.max);
    field("chars", (DWORD)metrics.first << 24 | (DWORD)metrics.last << 16 | (DWORD)metrics.def << 8 | metrics.brk);
    field("pitch", metrics.pitch);
    field("charset", metrics.charset);
    field("letters", (DWORD)letters[0]);
    field("cx", (DWORD)menu[0]);
    field("cy", (DWORD)menu[1]);
    widths("ascii", 0x20, 0x7E);
    widths("kana", 0xA1, 0xDF);
    SelectObject(paper.dc, old);
    DeleteObject(font);
    for (other = size; weight == 400 && other <= size + 4 && !matched(other, weight, picture); other++) {
    }
    put("\r\n");
}

/* 行の高さ height (正の値) を頼んだ MS Shell Dlg 2 の行の寸法。 */
static void cell(int height) {
    HGDIOBJ font = CreateFontA(height, 0, 0, 0, 400, 0, 0, 0, 0x80, 0, 0, 0, 0, "MS Shell Dlg 2");
    HGDIOBJ old = SelectObject(paper.dc, font);
    TEXTMETRICA metrics;
    GetTextMetricsA(paper.dc, &metrics);
    SelectObject(paper.dc, old);
    DeleteObject(font);
    put("cell");
    field("asked", (DWORD)height);
    field("height", (DWORD)metrics.height);
    field("ascent", (DWORD)metrics.ascent);
    field("internal", (DWORD)metrics.internal);
    field("ave", (DWORD)metrics.ave);
    put("\r\n");
}

static LRESULT WINAPI proc(HWND dialog, UINT message, WPARAM wparam, LPARAM lparam) {
    RECT rect = {4, 8, 400, 800};
    RECT client = {0, 0, 0, 0};
    (void)wparam;
    if (message != WM_INITDIALOG) {
        return 0;
    }
    MapDialogRect(dialog, &rect);
    GetClientRect(dialog, &client);
    put("dialog ");
    put((const char *)lparam);
    field("left", (DWORD)rect.left);
    field("top", (DWORD)rect.top);
    field("right", (DWORD)rect.right);
    field("bottom", (DWORD)rect.bottom);
    field("width", (DWORD)client.right);
    field("height", (DWORD)client.bottom);
    put("\r\n");
    EndDialog(dialog, 7);
    return 1;
}

void entry(void) {
    static const char *const DIALOGS[] = {"SHELL7", "SHELL8", "SHELL9", "SHELL10", "SHELL12", "LAUNCHER"};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shelldlg: start\r\n");
    paper = canvas(400, 80, 32);
    if (paper.bits == NULL) {
        ExitProcess(1);
    }
    SetTextColor(paper.dc, RGB(255, 255, 255));
    SetBkMode(paper.dc, TRANSPARENT);
    for (i = 8; i <= 32; i++) {
        row(i, 400);
        row(i, 700);
    }
    for (i = 10; i <= 39; i++) {
        cell(i);
    }
    for (i = 0; i < (int)(sizeof DIALOGS / sizeof DIALOGS[0]); i++) {
        DialogBoxParamA(GetModuleHandleA(NULL), DIALOGS[i], NULL, proc, (LPARAM)DIALOGS[i]);
    }
    put("shelldlg: end\r\n");
    ExitProcess(42);
}
