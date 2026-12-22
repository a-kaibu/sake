/*
 * 体験版 206195984562 (WinRAR の自己解凍書庫) が隠した RichEdit 1.0 に解凍の記録を足すゲスト (guest/sfxpress.c・guest/richja.c) の共通の
 * 部分: 送って答えを書く、メッセージを一つずつ取り出す、末尾に一行足す。guest/dlgwatch.h の後で読む。
 */
#ifndef RICHLOG_H
#define RICHLOG_H

#define EM_REPLACESEL 0x00C2u
#define EM_SETSEL 0x00B1u
#define EM_EXLIMITTEXT 0x0435u
#define EM_GETCHARFORMAT 0x043Au
#define EM_SETCHARFORMAT 0x0444u
#define EM_GETLINECOUNT 0x00BAu
#define CFM_BOLD 1u
#define SCF_SELECTION 1u
#define TAIL 100000000u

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

static DWORD send(const char *name, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD answer;
    DWORD error;
    put(name);
    put(".call\r\n");
    SetLastError(1234);
    answer = (DWORD)SendMessageA(hwnd, msg, wparam, lparam);
    error = GetLastError();
    line(name, answer);
    put(name);
    put(".error=");
    put_hex(error);
    put("\r\n");
    return answer;
}

/* 体験版の、メッセージを一つだけ取り出す関数 (0x402A7C)。取り出したか。キャレットの点滅 (WM_SYSTIMER 0x118) は、届くかが
   走る速さで変わるので、絵を変えないように配らず、書かない (配った絵は guest/richja.c の blink で測る)。 */
static int pump_one(void) {
    MSG msg;
    if (!PeekMessageA(&msg, NULL, 0, 0, 0) || !GetMessageA(&msg, NULL, 0, 0)) {
        return 0;
    }
    if (msg.message == 0x0118u) {
        return 1;
    }
    if (!quiet(msg.message)) {
        put("got ");
        word((DWORD)msg.hwnd);
        put(" ");
        put_hex(msg.message);
        put("\r\n");
    }
    TranslateMessage(&msg);
    DispatchMessageA(&msg);
    return 1;
}

static void pump(void) {
    int i;
    for (i = 0; i < 60 && pump_one(); i++) {
    }
    line("pumped", i < 60);
}

static void add_line(const char *text) {
    FORMAT format;
    unsigned char *raw = (unsigned char *)&format;
    DWORD i;
    for (i = 0; i < sizeof format; i++) {
        raw[i] = 0xCC;
    }
    send("tail", rich, EM_SETSEL, TAIL, TAIL);
    format.size = sizeof format;
    send("format.get", rich, EM_GETCHARFORMAT, 0, (LPARAM)&format);
    line("format.mask", format.mask);
    line("format.effects", format.effects);
    line("format.height", (DWORD)format.height);
    line("format.offset", (DWORD)format.offset);
    line("format.color", format.color);
    line("format.charset", format.charset);
    line("format.pitch", format.pitch);
    put("format.face=");
    put(format.face);
    put("\r\nformat.rest=");
    for (i = (DWORD)(format.face - (char *)&format); raw[i] != 0; i++) {
    }
    for (; i < sizeof format; i++) {
        put(" ");
        put_hex(raw[i]);
    }
    put("\r\n");
    format.charset = 0;
    format.mask = CFM_BOLD;
    send("format.set", rich, EM_SETCHARFORMAT, SCF_SELECTION, (LPARAM)&format);
    send("append", rich, EM_REPLACESEL, 0, (LPARAM)text);
    send("tail", rich, EM_SETSEL, TAIL, TAIL);
    send("break", rich, EM_REPLACESEL, 0, (LPARAM)"\r\n");
}

#endif
