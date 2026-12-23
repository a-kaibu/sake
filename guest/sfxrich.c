/*
 * 隠れた RichEdit 1.0 (riched32 の RICHEDIT) に、体験版 206195984562 (WinRAR の自己解凍書庫) が解凍の記録を一行ずつ足すときの答え・
 * 最後のエラー (呼ぶ前に 1234)・ダイアログへの知らせと、日本語の文字の並びと画素 (日本語版の Windows で測る)。
 *
 * 体験版と同じく、書体が「ＭＳ Ｐゴシック」9 ポイントのダイアログの子に作り、WM_SETFONT と EM_EXLIMITTEXT を送って隠し、全体を選んで
 * 空にし、末尾を選び、EM_GETCHARFORMAT で読んだ書式を EM_SETCHARFORMAT で太さだけ替え、文と改行を EM_REPLACESEL で足す。
 * 画素は WM_PRINTCLIENT で 24 ビットの面に描かせて、白でない所を行ごとに「左 長さ:色」で書く。
 */
#include "gdi.h"
#include "out.h"
#include "user.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

#define WM_GETTEXT 0x000Du
#define WM_GETTEXTLENGTH 0x000Eu
#define WM_INITDIALOG 0x0110u
#define WM_PRINTCLIENT 0x0318u
#define EM_GETSEL 0x00B0u
#define EM_SETSEL 0x00B1u
#define EM_GETLINECOUNT 0x00BAu
#define EM_LINEINDEX 0x00BBu
#define EM_REPLACESEL 0x00C2u
#define EM_GETFIRSTVISIBLELINE 0x00CEu
#define EM_POSFROMCHAR 0x00D6u
#define EM_EXLIMITTEXT 0x0435u
#define EM_GETCHARFORMAT 0x043Au
#define EM_GETEVENTMASK 0x043Bu
#define EM_SETCHARFORMAT 0x0444u
#define CFM_BOLD 1u
#define CFE_BOLD 1u
#define SCF_SELECTION 1u
#define TAIL 100000000u
#define MARK 1234u
#define PRF_CLIENT 4u
#define WHITE 0xFFFFFFu

/* CHARFORMATA。 */
typedef struct {
    DWORD size;
    DWORD mask;
    DWORD effects;
    LONG height;
    LONG offset;
    DWORD color;
    BYTE charset;
    BYTE pitch;
    char face[32];
} FORMAT;

static HWND rich;
static int calling;

static void value(const char *name, DWORD number) {
    put(" ");
    put(name);
    put("=");
    put_hex(number);
}

static DWORD call(const char *name, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD answer;
    DWORD error;
    calling = 1;
    SetLastError(MARK);
    answer = (DWORD)SendMessageA(rich, msg, wparam, lparam);
    error = GetLastError();
    calling = 0;
    put(name);
    value("answer", answer);
    value("error", error);
    put("\r\n");
    return answer;
}

static void format_line(const char *name, FORMAT *format, WPARAM selection) {
    unsigned char *raw = (unsigned char *)format;
    DWORD i;
    for (i = 0; i < sizeof *format; i++) {
        raw[i] = 0xCC;
    }
    format->size = sizeof *format;
    call(name, EM_GETCHARFORMAT, selection, (LPARAM)format);
    put("format");
    value("mask", format->mask);
    value("effects", format->effects);
    value("height", (DWORD)format->height);
    value("offset", (DWORD)format->offset);
    value("color", format->color);
    value("charset", format->charset);
    value("pitch", format->pitch);
    put(" face=");
    for (i = 0; i < sizeof format->face && format->face[i] != 0; i++) {
        put(" ");
        put_hex((unsigned char)format->face[i]);
    }
    put("\r\n");
}

static void inspect(void) {
    DWORD from = MARK;
    DWORD to = MARK;
    DWORD i;
    DWORD length = (DWORD)SendMessageA(rich, WM_GETTEXTLENGTH, 0, 0);
    char text[512];
    SendMessageA(rich, EM_GETSEL, (WPARAM)&from, (LPARAM)&to);
    put("state");
    value("length", length);
    value("from", from);
    value("to", to);
    value("lines", (DWORD)SendMessageA(rich, EM_GETLINECOUNT, 0, 0));
    value("first", (DWORD)SendMessageA(rich, EM_GETFIRSTVISIBLELINE, 0, 0));
    value("copied", (DWORD)SendMessageA(rich, WM_GETTEXT, sizeof text, (LPARAM)text));
    put("\r\ntext");
    for (i = 0; i < length && i < sizeof text; i++) {
        put(" ");
        put_hex((unsigned char)text[i]);
    }
    put("\r\n");
    for (i = 0; i <= length; i++) {
        POINT at = {-1, -1};
        SendMessageA(rich, EM_POSFROMCHAR, (WPARAM)&at, (LPARAM)i);
        put("at");
        value("char", i);
        value("x", (DWORD)at.x);
        value("y", (DWORD)at.y);
        put("\r\n");
    }
    for (i = 0; i < 6; i++) {
        put("line");
        value("number", i);
        value("start", (DWORD)SendMessageA(rich, EM_LINEINDEX, (WPARAM)i, 0));
        put("\r\n");
    }
}

static void picture(const char *name) {
    BITMAPINFO256 info;
    RECT client;
    DWORD *bits = NULL;
    HDC memory = CreateCompatibleDC(NULL);
    HBITMAP bitmap;
    HGDIOBJ was;
    DWORD x, y, wide, high;
    unsigned char *raw = (unsigned char *)&info;
    GetClientRect(rich, &client);
    wide = (DWORD)client.right;
    high = (DWORD)client.bottom;
    for (x = 0; x < sizeof info; x++) {
        raw[x] = 0;
    }
    *(DWORD *)&raw[0] = 40;
    *(LONG *)&raw[4] = (LONG)wide;
    *(LONG *)&raw[8] = -(LONG)high;
    *(DWORD *)&raw[12] = 1u | 32u << 16;
    bitmap = CreateDIBSection(memory, &info, 0, (LPVOID *)&bits, NULL, 0);
    was = SelectObject(memory, bitmap);
    for (x = 0; x < wide * high; x++) {
        bits[x] = 0x123456u;
    }
    put(name);
    value("wide", wide);
    value("high", high);
    value("answer", (DWORD)SendMessageA(rich, WM_PRINTCLIENT, (WPARAM)memory, PRF_CLIENT));
    put("\r\n");
    GdiFlush();
    for (y = 0; y < high; y++) {
        const DWORD *row = bits + y * wide;
        int some = 0;
        for (x = 0; x < wide;) {
            DWORD from = x;
            DWORD color = row[x] & 0xFFFFFFu;
            while (x < wide && (row[x] & 0xFFFFFFu) == color) {
                x++;
            }
            if (color != WHITE) {
                if (!some) {
                    put("row ");
                    put_hex(y);
                    some = 1;
                }
                put(" ");
                put_hex(from);
                put(",");
                put_hex(x - from);
                put(":");
                put_hex(color);
            }
        }
        if (some) {
            put("\r\n");
        }
    }
    SelectObject(memory, was);
    DeleteObject(bitmap);
    DeleteDC(memory);
}

/* 体験版の、記録に一行足す関数 (0x402E94)。`bold` なら太字で足し、後で戻す。 */
static void add_line(const char *text, int bold) {
    FORMAT format;
    call("tail", EM_SETSEL, TAIL, TAIL);
    format_line("format.get", &format, 0);
    format.charset = 0;
    format.mask = CFM_BOLD;
    if (bold) {
        format.effects |= CFE_BOLD;
    }
    call("format.set", EM_SETCHARFORMAT, SCF_SELECTION, (LPARAM)&format);
    call("append", EM_REPLACESEL, 0, (LPARAM)text);
    call("tail", EM_SETSEL, TAIL, TAIL);
    if (bold) {
        format.effects &= ~CFE_BOLD;
        call("format.back", EM_SETCHARFORMAT, SCF_SELECTION, (LPARAM)&format);
    }
    call("break", EM_REPLACESEL, 0, (LPARAM)"\r\n");
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    (void)lparam;
    if (calling && msg != 0x003Du && msg != 0x007Fu) {
        put("dialog");
        value("message", msg);
        value("wparam", wparam);
        put("\r\n");
    }
    if (msg == WM_INITDIALOG) {
        FORMAT format;
        rich = CreateWindowExA(0, "RichEdit", "", 0x50a10844u, 131, 14, 463, 198, hwnd, (HMENU)103, GetModuleHandleA(NULL), NULL);
        call("events", EM_GETEVENTMASK, 0, 0);
        format_line("made", &format, 0);
        call("font", 0x0030u, (WPARAM)SendMessageA(hwnd, 0x0031u, 0, 0), 0);
        format_line("fonted", &format, 0);
        call("limit", EM_EXLIMITTEXT, 0, 0x400000);
        ShowWindow(rich, 0);
        call("all", EM_SETSEL, 0, -1);
        call("clear", EM_REPLACESEL, 0, (LPARAM)"");
        inspect();
        /* 「いたずら体験版2\bgm.fpk を解凍しています」。 */
        add_line("\x82\xa2\x82\xbd\x82\xb8\x82\xe7\x91\xcc\x8c\xb1\x94\xc5\x32\\bgm.fpk \x82\xf0\x89\xf0\x93\x80\x82\xb5\x82\xc4\x82\xa2\x82\xdc\x82\xb7", 0);
        inspect();
        picture("one");
        /* 「いたずら体験版2\data.fpk を解凍しています」。 */
        add_line("\x82\xa2\x82\xbd\x82\xb8\x82\xe7\x91\xcc\x8c\xb1\x94\xc5\x32\\data.fpk \x82\xf0\x89\xf0\x93\x80\x82\xb5\x82\xc4\x82\xa2\x82\xdc\x82\xb7", 0);
        inspect();
        picture("two");
        EndDialog(hwnd, 5);
        return 1;
    }
    return 0;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sfxrich: start\r\n");
    put("load");
    value("riched32", LoadLibraryA("riched32.dll") != NULL);
    put("\r\nresult");
    value("answer", (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), "RICHDLG", NULL, dialog_proc, 0));
    put("\r\nsfxrich: end\r\n");
    ExitProcess(42);
}
