/*
 * MessageBoxA の縦断シナリオ。SkiFree はコースを滑り終えると成績を MessageBoxA (OK だけ) で出す。
 *
 * タイマーの手続きから、開いた箱 (クラス #32770) の様子を書いて閉じる。
 *
 * - box: 画面の大きさから引いた左上 (画面の中央との差の 2 倍)、外の大きさ、クライアントの大きさと左上のずれ、様式、拡張の様式、
 *   DM_GETDEFID、前面か。
 * - kid: 子の並びの順の、クラス、番号、様式、拡張の様式、クライアントの座標の矩形、文字、WM_GETFONT のフォント。
 * - pixel: 箱の DC の画素 (クライアントの座標)。
 */
#include "out.h"
#include "input.h"

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    unsigned char italic;
    unsigned char underline;
    unsigned char strike;
    unsigned char charset;
    unsigned char out_precision;
    unsigned char clip_precision;
    unsigned char quality;
    unsigned char pitch;
    char face[32];
} LOGFONTA;

IMPORT int WINAPI MessageBoxA(HWND owner, LPCSTR text, LPCSTR caption, UINT type);
#ifdef SAKE_MSGBOXW
/* guest/msgboxw.c: 同じ箱を MessageBoxW で開き、箱と子が W のウィンドウかも書く。 */
IMPORT int WINAPI MessageBoxW(HWND owner, const unsigned short *text, const unsigned short *caption, UINT type);
IMPORT BOOL WINAPI IsWindowUnicode(HWND hwnd);
IMPORT int WINAPI GetWindowTextW(HWND hwnd, unsigned short *text, int room);

static const unsigned short *widened(unsigned short *out, LPCSTR text) {
    int i = 0;
    if (text == NULL) {
        return NULL;
    }
    do {
        out[i] = (unsigned char)text[i];
    } while (text[i++] != 0);
    return out;
}

/* W の子の文字は W で読む (7-Zip の 7zG も W の関数だけを使う)。 */
static int read_text(HWND kid, char *out, int room) {
    static unsigned short wide[512];
    int count = GetWindowTextW(kid, wide, 512), i;
    for (i = 0; i < count && i < room - 1; i++) {
        out[i] = (char)wide[i];
    }
    return i;
}

static int open_box(HWND owner, LPCSTR text, LPCSTR caption, UINT type) {
    static unsigned short body[2048], title[2048];
    return MessageBoxW(owner, widened(body, text), widened(title, caption), type);
}
#else
#define open_box MessageBoxA
#define read_text GetWindowTextA
#endif
IMPORT UINT WINAPI SetTimer(HWND hwnd, UINT id, UINT milliseconds, void(WINAPI *proc)(HWND, UINT, UINT, DWORD));
IMPORT BOOL WINAPI KillTimer(HWND hwnd, UINT id);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int max);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT int WINAPI GetObjectA(HANDLE object, int size, void *out);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT DWORD WINAPI GetPixel(HANDLE dc, int x, int y);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
/* TEXTMETRICA は 20 バイトの欄と 4 バイトの LONG 11 個。 */
typedef struct {
    LONG height, ascent, descent, internal, external, average, maximum, weight, overhang, x, y;
    unsigned char first, last, fallback, brk, italic, underlined, struck, pitch, charset;
} METRICS;
IMPORT BOOL WINAPI GetTextMetricsA(HANDLE dc, METRICS *out);

/* 子の書体の寸法は一度だけ書く。 */
static int measured;

#define GW_HWNDNEXT 2
#define GW_CHILD 5
#define DM_GETDEFID 0x0400u
#define WM_GETFONT 0x0031u
#define WM_COMMAND 0x0111u
#define WM_CLOSE 0x0010u
#define GW_OWNER 4


IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);
IMPORT HWND WINAPI CreateWindowExA(DWORD ex, LPCSTR cls, LPCSTR name, DWORD style, int x, int y, int w, int h, HWND parent, void *menu, void *instance, void *param);

typedef BOOL(WINAPI *ENUMPROC)(HWND, LPARAM);
IMPORT BOOL WINAPI EnumThreadWindows(DWORD thread, ENUMPROC proc, LPARAM lparam);

IMPORT HWND WINAPI GetFocus(void);

#define WM_KEYDOWN 0x0100u
#define KEY 0x10000u

/* 箱に送るもの。下の 16 ビットがボタンの番号、KEY があれば仮想キーで、24 ビット目より上は先に押すキー。 */
static UINT command;

static void number(const char *name, long value) {
    put(name);
    put_hex((DWORD)value);
}

static HWND owned_by;
static int logging;

/* 持ち主が箱の間に受けるメッセージ。 */
static LRESULT WINAPI owner_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    /* WM_TIMER と WM_ENTERIDLE、ほかのプロセス (タスクバーなど) から来る WM_GETICON・WM_DWMNCRENDERINGCHANGED・登録したメッセージは書かない。 */
    /* マウスの位置しだいの WM_SETCURSOR・WM_NCHITTEST・WM_MOUSEMOVE も書かない。WM_SETFOCUS の wParam は窓のハンドルなので有無だけを書く。 */
    if (logging && msg != 0x113 && msg != 0x121 && msg != 0x7f && msg != 0x31f && msg != 0x20 && msg != 0x84 && msg != 0x200 && msg < 0xc000) {
        number(" m=", (long)msg);
        number(" w=", msg == 0x07 ? wparam != 0 : (long)wparam);
        number(" enabled=", IsWindowEnabled(hwnd));
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void describe(HWND box) {
    RECT window, client, rect;
    POINT origin = {0, 0};
    HWND kid;
    GetWindowRect(box, &window);
    GetClientRect(box, &client);
    ClientToScreen(box, &origin);
    put("box");
    number(" size=", window.right - window.left);
    number(",", window.bottom - window.top);
    number(" client=", client.right);
    number(",", client.bottom);
    number(" at=", origin.x - window.left);
    number(",", origin.y - window.top);
    number(" style=", GetWindowLongA(box, -16));
    number(" ex=", GetWindowLongA(box, -20));
    number(" def=", SendMessageA(box, DM_GETDEFID, 0, 0));
#ifdef SAKE_MSGBOXW
    number(" unicode=", IsWindowUnicode(box));
#endif
    if (owned_by != NULL) {
        number(" owner=", GetWindow(box, GW_OWNER) == owned_by);
        number(" enabled=", IsWindowEnabled(owned_by));
    }
    put("\r\n");
    for (kid = GetWindow(box, GW_CHILD); kid != NULL; kid = GetWindow(kid, GW_HWNDNEXT)) {
        char name[64], text[512];
        LOGFONTA font;
        HANDLE handle;
        POINT corner = {0, 0};
        int i;
        GetClassNameA(kid, name, sizeof name);
        text[read_text(kid, text, sizeof text)] = 0;
        for (i = 0; text[i] != 0; i++) {
            if (text[i] == '\r' || text[i] == '\n') {
                text[i] = '|';
            }
        }
        GetWindowRect(kid, &rect);
        ClientToScreen(box, &corner);
        put("kid ");
        put(name);
#ifdef SAKE_MSGBOXW
        number(" unicode=", IsWindowUnicode(kid));
#endif
        number(" id=", GetWindowLongA(kid, -12));
        number(" style=", GetWindowLongA(kid, -16));
        number(" ex=", GetWindowLongA(kid, -20));
        number(" at=", rect.left - corner.x);
        number(",", rect.top - corner.y);
        number(" size=", rect.right - rect.left);
        number(",", rect.bottom - rect.top);
        put(" text=[");
        put(text);
        put("]");
        handle = (HANDLE)SendMessageA(kid, WM_GETFONT, 0, 0);
        if (handle != NULL && GetObjectA(handle, sizeof font, &font) != 0) {
            number(" font=", font.height);
            number(",", font.weight);
            number(",", font.charset);
            number(",", font.quality);
            put(",");
            put(font.face);
        }
        put("\r\n");
        if (handle != NULL && !measured) {
            METRICS tm;
            HANDLE dc = GetDC(box);
            SelectObject(dc, handle);
            GetTextMetricsA(dc, &tm);
            ReleaseDC(box, dc);
            number("metrics height=", tm.height);
            number(" ascent=", tm.ascent);
            number(" average=", tm.average);
            number(" charset=", tm.charset);
            number(" pitch=", tm.pitch);
            number(" first=", tm.first);
            number(" last=", tm.last);
            number(" default=", tm.fallback);
            number(" break=", tm.brk);
            put("\r\n");
            measured = 1;
        }
    }
    {
        HANDLE dc = GetDC(box);
        int x[] = {1, 1, 1, client.right - 2, client.right / 2};
        int y[] = {1, client.bottom - 1, client.bottom - 45, 1, client.bottom - 42};
        int i;
        put("pixel");
        for (i = 0; i < 5; i++) {
            number(" ", (long)GetPixel(dc, x[i], y[i]));
        }
        put("\r\n");
        ReleaseDC(box, dc);
    }
}

static HWND found;
static int ticks;
static int nudges;

static BOOL WINAPI look(HWND hwnd, LPARAM unused) {
    char name[64];
    (void)unused;
    GetClassNameA(hwnd, name, sizeof name);
    if (name[0] == '#') {
        found = hwnd;
    }
    return 1;
}

/* 箱を見つけたら書いて command を送る。閉じなければ WM_CLOSE を送り、それでも閉じなければ終わる。 */
static void WINAPI tick(HWND hwnd, UINT msg, UINT id, DWORD time) {
    (void)hwnd;
    (void)msg;
    (void)id;
    (void)time;
    found = NULL;
    EnumThreadWindows(GetCurrentThreadId(), look, 0);
    if (++ticks > 20) {
        put("no box or stuck\r\n");
        ExitProcess(1);
    }
    if (found == NULL) {
        return;
    }
    if (command != 0) {
        UpdateWindow(found);
        number("front=", GetActiveWindow() == found);
        put("\r\n");
        describe(found);
        if (command & KEY) {
            HWND focus = GetFocus();
            number("focus id=", GetWindowLongA(focus, -12));
            put("\r\n");
            if (command >> 24) {
                PostMessageA(focus, WM_KEYDOWN, command >> 24, 0);
            }
            PostMessageA(focus, WM_KEYDOWN, command & 0xff, 0);
        } else {
            PostMessageA(found, WM_COMMAND, command, 0);
        }
        command = 0;
    } else {
        put("still open\r\n");
        if (nudges++ == 0) {
            PostMessageA(found, WM_CLOSE, 0, 0);
        } else {
            PostMessageA(found, WM_COMMAND, (WPARAM)(SendMessageA(found, DM_GETDEFID, 0, 0) & 0xffff), 0);
        }
    }
}

static void show(const char *name, HWND owner, LPCSTR text, LPCSTR caption, UINT type, UINT answer) {
    int got;
    UINT timer;
    put(name);
    put(":\r\n");
    command = answer;
    ticks = 0;
    nudges = 0;
    timer = SetTimer(NULL, 0, 500, tick);
    SetLastError(1234);
    got = open_box(owner, text, caption, type);
    number("got=", got);
    number(" error=", (long)GetLastError());
    put("\r\n");
    KillTimer(NULL, timer);
}

/* 折り返しと上限の幅を見る文: word を count 回。 */
static void repeated(const char *name, const char *word, int count, const char *caption) {
    static char text[2048];
    int at = 0, i, j;
    for (i = 0; i < count; i++) {
        for (j = 0; word[j] != 0; j++) {
            text[at++] = word[j];
        }
    }
    text[at] = 0;
    show(name, NULL, caption != NULL ? "a" : text, caption != NULL ? text : "R", 0, 2);
}

static void repeated_three(const char *name, int count) {
    static char text[128];
    int i;
    for (i = 0; i < count; i++) {
        text[i] = 'e';
    }
    text[count] = 0;
    show(name, NULL, text, "R", 3, 6);
}

void entry(void) {
    int count;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("msgbox: start\r\n");
    number("screen=", GetSystemMetrics(0));
    number(",", GetSystemMetrics(1));
    put("\r\n");
    show("short", NULL, "a", "T", 0, 2);
    show("skifree", NULL, "        5 <-- that's you!\n      -52", "High Scores", 0, 2);
    show("empty", NULL, "", "", 0, 2);
    show("null_caption", NULL, "text", NULL, 0, 2);
    show("lines", NULL, "one\ntwo\nthree\nfour", "Lines", 0, 2);
    show("long", NULL,
         "The quick brown fox jumps over the lazy dog and keeps running until the line is far too long for one box, "
         "so it wraps to another line and then perhaps to one more after that.",
         "Long", 0, 2);
    show("word", NULL, "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz", "Word", 0, 2);
    show("caption", NULL, "a", "A much longer caption than the text in the box has, far longer indeed", 0, 2);
    show("tab", NULL, "a\tb\nabc\td", "Tab", 0, 2);
    show("ok_idok", NULL, "a", "T", 0, 1);
    show("okcancel_cancel", NULL, "Choose", "Two", 1, 1);
    show("yesno_cancel", NULL, "Choose", "Two", 4, 2);
    show("okcancel", NULL, "Choose", "Two", 1, 2);
    show("yesno", NULL, "Choose", "Two", 4, 7);
    show("yesnocancel", NULL, "Choose", "Three", 3, 6);
    repeated("words_20", "ab ", 20, NULL);
    repeated("words_40", "ab ", 40, NULL);
    repeated("words_200", "ab ", 200, NULL);
    repeated("solid_30", "m", 30, NULL);
    repeated("solid_60", "m", 60, NULL);
    repeated("caption_40", "W", 40, "c");
    repeated("caption_200", "W", 200, "c");
    repeated("steps_13", "m", 13, NULL);
    repeated("steps_14", "m", 14, NULL);
    repeated("steps_15", "m", 15, NULL);
    repeated("steps_16", "m", 16, NULL);
    repeated("steps_17", "i", 41, NULL);
    repeated("steps_18", "i", 43, NULL);
    repeated("steps_19", "e", 17, NULL);
    repeated("steps_20", "e", 19, NULL);
    repeated("cap_w10", "W", 10, "c");
    repeated("cap_w20", "W", 20, "c");
    repeated("cap_i50", "i", 50, "c");
    repeated("cap_e31", "e", 31, "c");
    show("wide_two", NULL, "one two three four five six seven eight nine ten", "Two", 1, 1);
    show("wide_three", NULL, "one two three four five six seven eight nine ten", "Three", 3, 6);
    show("abort", NULL, "a", "A", 2, 5);
    show("retry", NULL, "a", "R", 5, 4);
    show("trycontinue", NULL, "a", "C", 6, 11);
    show("second", NULL, "a", "S", 0x103, 7);
    show("third", NULL, "a", "S", 0x203, 7);
    show("topmost", NULL, "a", "M", 0x40000, 2);
    for (count = 0; count < 6; count++) {
        static const char *const names[] = {"three_45", "three_46", "three_47", "three_48", "three_49", "three_50"};
        repeated_three(names[count], 45 + count);
    }
    show("enter_ok", NULL, "a", "K", 0, KEY | 0x0d);
    show("space_ok", NULL, "a", "K", 0, KEY | 0x20);
    show("escape_ok", NULL, "a", "K", 0, KEY | 0x1b);
    show("escape_okcancel", NULL, "a", "K", 1, KEY | 0x1b);
    show("escape_yesno", NULL, "a", "K", 4, KEY | 0x1b);
    show("enter_yesno", NULL, "a", "K", 4, KEY | 0x0d);
    show("tab_enter", NULL, "a", "K", 3, (0x09u << 24) | KEY | 0x0d);
    show("right_enter", NULL, "a", "K", 3, (0x27u << 24) | KEY | 0x0d);
    {
        WNDCLASSA class = {0};
        class.proc = owner_proc;
        class.class_name = "owner";
        RegisterClassA(&class);
    }
    owned_by = CreateWindowExA(0, "owner", "Owner", 0x00cf0000, 10, 10, 300, 200, NULL, NULL, NULL, NULL);
    ShowWindow(owned_by, 5);
    UpdateWindow(owned_by);
    logging = 1;
    show("owned", owned_by, "a", "O", 0, 2);
    logging = 0;
    number("after enabled=", IsWindowEnabled(owned_by));
    number(" front=", GetActiveWindow() == owned_by);
    put("\r\n");
    put("msgbox: exit\r\n");
    ExitProcess(42);
}
