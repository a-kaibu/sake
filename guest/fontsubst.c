/*
 * 日本語版 Windows (932) のシェルのダイアログの書体 MS Shell Dlg と、テンプレートの文字集合 (体験版 4907 の起動メニューは DIALOGEX の
 * FONT 8, "MS Shell Dlg", 400, 0, 1)。作ったフォントごとに、名前・寸法・幅・画素を MS UI Gothic と並べて出す。ダイアログは見せず、
 * WM_INITDIALOG の中で終える。
 */
#include "out.h"
#include "gdi.h"
#include "user.h"
#include "canvas.h"

typedef struct {
    LONG height, width, escapement, orientation, weight;
    unsigned char italic, underline, strike_out, char_set, out_precision, clip_precision, quality, pitch_and_family;
    char face[32];
} LOGFONTA;

typedef struct {
    LONG height, ascent, descent, internal, external, ave, max, weight, overhang, aspect_x, aspect_y;
    unsigned char first, last, def, brk, italic, underlined, struck, pitch, charset;
} TEXTMETRICA;

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT int WINAPI GetTextFaceA(HDC dc, int size, char *name);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, TEXTMETRICA *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, void *size);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *s, int len);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, const char *name, HWND owner, LRESULT(WINAPI *proc)(HWND, UINT, WPARAM, LPARAM), LPARAM value);
IMPORT BOOL WINAPI EndDialog(HWND dialog, LRESULT value);
IMPORT BOOL WINAPI MapDialogRect(HWND dialog, RECT *rect);

#define TRANSPARENT 1
#define WM_INITDIALOG 0x0110
#define WM_GETFONT 0x0031

static CANVAS paper;

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void words(const char *name, const char *text, int length) {
    LONG size[2] = {0, 0};
    GetTextExtentPoint32A(paper.dc, text, length, size);
    wash(&paper, 0);
    TextOutA(paper.dc, 5, 3, text, length);
    put(" ");
    put(name);
    put("=");
    put_hex((DWORD)size[0]);
    put(",");
    put_hex((DWORD)size[1]);
    put(",");
    put_hex(digest(&paper));
}

/*
 * フォント font の論理フォントと、drawn なら選んだときの名前・寸法・幅・画素。文字集合 0 の 0x80 以上のバイトは西欧の字として読むので、
 * 日本語の文字列は日本語の文字集合のときだけ描く。
 */
static void show(HGDIOBJ font, BOOL drawn) {
    /* 起動メニュー */
    static const char MENU[] = "\x8b\x4e\x93\xae\x83\x81\x83\x6a\x83\x85\x81\x5b";
    static const char LATIN[] = "(640x480) W_g@";
    static const char HALF[] = "\xb1\xb2\xb3";
    char face[64];
    TEXTMETRICA metrics;
    LOGFONTA logical;
    HGDIOBJ old = SelectObject(paper.dc, font);
    int i;
    for (i = 0; i < 64; i++) {
        face[i] = 0;
    }
    if (GetObjectA(font, sizeof logical, &logical) != 0) {
        put(" logical=");
        put(logical.face);
        field("height", (DWORD)logical.height);
        field("weight", (DWORD)logical.weight);
        field("charset", logical.char_set);
        field("precision", logical.out_precision);
        field("clip", logical.clip_precision);
        field("quality", logical.quality);
        field("pitch", logical.pitch_and_family);
    }
    if (!drawn) {
        put("\r\n");
        SelectObject(paper.dc, old);
        return;
    }
    GetTextFaceA(paper.dc, 64, face);
    put("\r\n  face=");
    put(face);
    GetTextMetricsA(paper.dc, &metrics);
    field("height", (DWORD)metrics.height);
    field("ascent", (DWORD)metrics.ascent);
    field("ave", (DWORD)metrics.ave);
    field("max", (DWORD)metrics.max);
    field("chars", (DWORD)metrics.first << 24 | (DWORD)metrics.last << 16 | (DWORD)metrics.def << 8 | metrics.brk);
    field("pitch", metrics.pitch);
    field("charset", metrics.charset);
    put("\r\n  text:");
    words("latin", LATIN, sizeof LATIN - 1);
    if (metrics.charset == 0x80) {
        words("menu", MENU, sizeof MENU - 1);
        words("half", HALF, sizeof HALF - 1);
    }
    put("\r\n");
    SelectObject(paper.dc, old);
}

typedef struct {
    const char *name;
    /* 描くか (DS_SHELLFONT の MS Shell Dlg 2 は Windows では Tahoma、CI と sake の機械には無い)。 */
    BOOL drawn;
} DIALOG;

static LRESULT WINAPI proc(HWND dialog, UINT message, WPARAM wparam, LPARAM lparam) {
    RECT rect = {4, 8, 40, 80};
    const DIALOG *asked;
    (void)wparam;
    if (message != WM_INITDIALOG) {
        return 0;
    }
    asked = (const DIALOG *)lparam;
    put("dialog.");
    put(asked->name);
    put(":");
    show((HGDIOBJ)SendMessageA(dialog, WM_GETFONT, 0, 0), asked->drawn);
    if (asked->drawn) {
        MapDialogRect(dialog, &rect);
        put(" ");
        field("left", (DWORD)rect.left);
        field("top", (DWORD)rect.top);
        field("right", (DWORD)rect.right);
        field("bottom", (DWORD)rect.bottom);
        put("\r\n");
    }
    EndDialog(dialog, 7);
    return 1;
}

void entry(void) {
    static const char *const FACES[] = {"MS Shell Dlg", "MS UI Gothic", "ms shell dlg", "MS PGothic", "SakeMissing"};
    static const DWORD CHARSETS[] = {0, 1, 0x80};
    static const int HEIGHTS[] = {-11, -24};
    static const DIALOG DIALOGS[] = {{"ANSI", FALSE}, {"DEFAULT", FALSE}, {"SHIFTJIS", FALSE}, {"NOSHELL", TRUE}, {"NOSHELLANSI", TRUE}, {"NAMED", TRUE}, {"NAMEDANSI", TRUE}, {"OLDFORM", TRUE}};
    int face;
    int set;
    int height;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fontsubst: start\r\n");
    paper = canvas(200, 40, 32);
    if (paper.bits == NULL) {
        ExitProcess(1);
    }
    SetTextColor(paper.dc, RGB(255, 255, 255));
    SetBkMode(paper.dc, TRANSPARENT);
    for (face = 0; face < 5; face++) {
        for (set = 0; set < 3; set++) {
            /* 文字集合 0 の無い書体は Arial になる (CI と sake の機械には無い)。 */
            if (face == 4 && set == 0) {
                continue;
            }
            for (height = 0; height < 2; height++) {
                HGDIOBJ font = CreateFontA(HEIGHTS[height], 0, 0, 0, 400, 0, 0, 0, CHARSETS[set], 0, 0, 0, 0, FACES[face]);
                put("font:");
                show(font, TRUE);
                DeleteObject(font);
            }
        }
    }
    for (set = 0; set < 8; set++) {
        DWORD ended = (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), DIALOGS[set].name, NULL, proc, (LPARAM)&DIALOGS[set]);
        line("ended", ended);
    }
    put("fontsubst: end\r\n");
    ExitProcess(42);
}
