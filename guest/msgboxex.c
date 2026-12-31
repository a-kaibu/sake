/*
 * MessageBoxExA・W と MessageBoxIndirectA・W。タイマーの手続きから、開いた箱の大きさと既定のボタンと子の番号と文字を書いて、
 * 指定のボタンで閉じる。言語の番号を変えた箱と、MSGBOXPARAMS の大きさの欄を変えた呼び出しの、戻り値と最後のエラーも書く。
 */
#include "out.h"
#include "user.h"

typedef struct {
    UINT size;
    HWND owner;
    HINSTANCE instance;
    const void *text;
    const void *caption;
    DWORD style;
    const void *icon;
    UINT_PTR help;
    void *callback;
    DWORD language;
} PARAMS;

IMPORT int WINAPI MessageBoxExA(HWND owner, const char *text, const char *caption, UINT type, unsigned short language);
IMPORT int WINAPI MessageBoxExW(HWND owner, const unsigned short *text, const unsigned short *caption, UINT type, unsigned short language);
IMPORT int WINAPI MessageBoxIndirectA(const PARAMS *params);
IMPORT int WINAPI MessageBoxIndirectW(const PARAMS *params);
IMPORT UINT WINAPI SetTimer(HWND hwnd, UINT id, UINT milliseconds, TIMERPROC proc);
IMPORT BOOL WINAPI KillTimer(HWND hwnd, UINT id);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int room);
IMPORT int WINAPI GetWindowTextW(HWND hwnd, unsigned short *text, int room);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HINSTANCE WINAPI GetModuleHandleA(const char *name);

#define MARK 1234u
#define DM_GETDEFID 0x0400u
#define WM_COMMAND 0x0111u

static UINT press;
static UINT timer;
/* W 版で開いた箱は W 版で文字を読む。 */
static int wide;

/* 箱かその子の文字 (ASCII) を読む。 */
static void read_text(HWND hwnd, char *text) {
    unsigned short units[128];
    int i;
    text[0] = 0;
    if (!wide) {
        GetWindowTextA(hwnd, text, 128);
        return;
    }
    units[0] = 0;
    GetWindowTextW(hwnd, units, 128);
    for (i = 0; units[i] != 0 && i < 127; i++) {
        text[i] = (char)units[i];
    }
    text[i] = 0;
}

static void number(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static void CALLBACK close_box(HWND hwnd, UINT message, UINT_PTR id, DWORD time) {
    HWND box = GetActiveWindow(), kid;
    RECT rect;
    char text[128];
    (void)hwnd;
    (void)message;
    (void)time;
    if (box == NULL) {
        return;
    }
    KillTimer(NULL, id);
    GetWindowRect(box, &rect);
    read_text(box, text);
    number("  box size=", (DWORD)(rect.right - rect.left));
    number(",", (DWORD)(rect.bottom - rect.top));
    number(" def=", (DWORD)SendMessageA(box, DM_GETDEFID, 0, 0));
    put(" title=[");
    put(text);
    put("]\r\n");
    for (kid = GetWindow(box, 5); kid != NULL; kid = GetWindow(kid, 2)) {
        read_text(kid, text);
        number("  kid id=", (DWORD)GetWindowLongA(kid, -12));
        put(" text=[");
        put(text);
        put("]\r\n");
    }
    SendMessageA(box, WM_COMMAND, press, 0);
}

static void opening(const char *name, UINT button) {
    put(name);
    put("\r\n");
    press = button;
    timer = SetTimer(NULL, 0, 200, close_box);
    SetLastError(MARK);
}

static void closed(int result) {
    DWORD error = GetLastError();
    /* 箱を開かずに戻った呼び出しのタイマーは、次の箱を閉じる前に止める。 */
    KillTimer(NULL, timer);
    number("  returned=", (DWORD)result);
    number(" error=", error);
    put("\r\n");
}

static const unsigned short wide_body[] = {'W', 'i', 'd', 'e', 0};
static const unsigned short wide_title[] = {'T', 0};

void entry(void) {
    static PARAMS params;
    UINT sizes[] = {0, sizeof(PARAMS) - 4, sizeof(PARAMS) + 4};
    int i;
    out = GetStdHandle((DWORD)-11);
    GetSystemMetrics(0);
    opening("ex_neutral", 6);
    closed(MessageBoxExA(NULL, "Body", "Title", 4, 0));
    opening("ex_english", 7);
    closed(MessageBoxExA(NULL, "Body", "Title", 4, 0x0409));
    opening("ex_japanese", 1);
    closed(MessageBoxExA(NULL, "Body", "Title", 1, 0x0411));
    opening("ex_german", 2);
    closed(MessageBoxExA(NULL, "Body", NULL, 1, 0x0407));
    wide = 1;
    opening("ex_wide", 2);
    closed(MessageBoxExW(NULL, wide_body, wide_title, 0, 0));
    wide = 0;
    params.size = sizeof params;
    params.text = "Indirect";
    params.caption = "Params";
    params.style = 4;
    opening("indirect", 6);
    closed(MessageBoxIndirectA(&params));
    params.caption = NULL;
    params.style = 0x101;
    params.language = 0x0411;
    opening("indirect_no_caption", 2);
    closed(MessageBoxIndirectA(&params));
    params.text = wide_body;
    params.caption = wide_title;
    params.style = 0;
    params.language = 0;
    wide = 1;
    opening("indirect_wide", 2);
    closed(MessageBoxIndirectW(&params));
    wide = 0;
    params.text = "Sized";
    params.caption = "S";
    for (i = 0; i < 3; i++) {
        params.size = sizes[i];
        opening("indirect_size", 2);
        number("  size=", sizes[i]);
        put("\r\n");
        closed(MessageBoxIndirectA(&params));
    }
    /* 本文と題に文字列の資源の番号を渡す。 */
    params.size = sizeof params;
    params.instance = GetModuleHandleA(NULL);
    params.text = (const void *)101;
    params.caption = (const void *)102;
    opening("indirect_resource", 2);
    closed(MessageBoxIndirectA(&params));
    wide = 1;
    opening("indirect_resource_wide", 2);
    closed(MessageBoxIndirectW(&params));
    wide = 0;
    params.text = (const void *)103;
    opening("indirect_missing_text", 2);
    closed(MessageBoxIndirectA(&params));
    params.text = "Body";
    params.caption = (const void *)103;
    opening("indirect_missing_caption", 2);
    closed(MessageBoxIndirectA(&params));
    ExitProcess(42);
}
