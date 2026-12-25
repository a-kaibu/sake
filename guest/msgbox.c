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

#define GW_HWNDNEXT 2
#define GW_CHILD 5
#define DM_GETDEFID 0x0400u
#define WM_GETFONT 0x0031u
#define WM_COMMAND 0x0111u
#define WM_CLOSE 0x0010u
#define GW_OWNER 4


IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);
IMPORT HWND WINAPI CreateWindowExA(DWORD ex, LPCSTR cls, LPCSTR name, DWORD style, int x, int y, int w, int h, HWND parent, void *menu, void *instance, void *param);

typedef struct {
    long cx, cy;
} SIZE;
IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *value, UINT flags);
IMPORT int WINAPI DrawTextA(HANDLE dc, LPCSTR text, int length, RECT *rect, UINT format);
IMPORT HANDLE WINAPI CreateFontIndirectA(const LOGFONTA *font);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HANDLE dc, LPCSTR text, int length, SIZE *size);

typedef BOOL(WINAPI *ENUMPROC)(HWND, LPARAM);
IMPORT BOOL WINAPI EnumThreadWindows(DWORD thread, ENUMPROC proc, LPARAM lparam);

static UINT command;

static void number(const char *name, long value) {
    put(name);
    put_hex((DWORD)value);
}

static HWND owned_by;
static int logging;

/* 持ち主が箱の間に受けるメッセージ。 */
static LRESULT WINAPI owner_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg != 0x113 && msg != 0x121) {
        number(" m=", (long)msg);
        number(" w=", (long)wparam);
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
        text[GetWindowTextA(kid, text, sizeof text)] = 0;
        for (i = 0; text[i] != 0; i++) {
            if (text[i] == '\r' || text[i] == '\n') {
                text[i] = '|';
            }
        }
        GetWindowRect(kid, &rect);
        ClientToScreen(box, &corner);
        put("kid ");
        put(name);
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
        PostMessageA(found, WM_COMMAND, command, 0);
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

typedef struct {
    UINT size;
    int border, scroll_width, scroll_height, caption_width, caption_height;
    LOGFONTA caption;
    int small_width, small_height;
    LOGFONTA small_caption;
    int menu_width, menu_height;
    LOGFONTA menu, status, message;
    int padded;
} METRICS;

static void face(const char *name, const LOGFONTA *font) {
    put(name);
    number(" height=", font->height);
    number(" weight=", font->weight);
    number(" quality=", font->quality);
    put(" face=");
    put(font->face);
    put("\r\n");
}

/* 箱の書体と、USER が箱の文字を測るのに使うはずの GDI の答え。 */
static void measure(void) {
    static const char *const texts[] = {
        "a", "", "Choose", "text", "one\ntwo\nthree\nfour", "a\tb\nabc\td", "        5 <-- that's you!\n      -52",
        ("The quick brown fox jumps over the lazy dog and keeps running until the line is far too long for one box, "
         "so it wraps to another line and then perhaps to one more after that."),
        "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz",
        "T", "High Scores", "Two", "Three", "A much longer caption than the text in the box has, far longer indeed",
    };
    METRICS metrics;
    HANDLE dc, message, caption;
    unsigned i;
    metrics.size = sizeof metrics;
    number("size=", sizeof metrics);
    number(" ok=", SystemParametersInfoA(0x29, sizeof metrics, &metrics, 0));
    number(" border=", metrics.border);
    number(" caption=", metrics.caption_height);
    number(" padded=", metrics.padded);
    put("\r\n");
    face("message", &metrics.message);
    face("caption", &metrics.caption);
    metrics.message.height = -11;
    dc = GetDC(NULL);
    message = CreateFontIndirectA(&metrics.message);
    caption = CreateFontIndirectA(&metrics.caption);
    for (i = 0; i < sizeof texts / sizeof texts[0]; i++) {
        RECT plain = {0, 0, 4000, 0}, edit = {0, 0, 4000, 0}, narrow = {0, 0, 366, 0};
        SIZE size;
        int length = 0;
        while (texts[i][length] != 0) {
            length++;
        }
        SelectObject(dc, message);
        DrawTextA(dc, texts[i], -1, &plain, 0x0c50);
        DrawTextA(dc, texts[i], -1, &edit, 0x2c50);
        DrawTextA(dc, texts[i], -1, &narrow, 0x2c50);
        number("text ", (long)i);
        number(" plain=", plain.right);
        number(",", plain.bottom);
        number(" edit=", edit.right);
        number(",", edit.bottom);
        number(" narrow=", narrow.right);
        number(",", narrow.bottom);
        SelectObject(dc, caption);
        GetTextExtentPoint32A(dc, texts[i], length, &size);
        number(" cap=", size.cx);
        number(",", size.cy);
        put("\r\n");
    }
    ReleaseDC(NULL, dc);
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
    got = MessageBoxA(owner, text, caption, type);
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
    {
        METRICS metrics;
        HANDLE dc = GetDC(NULL);
        RECT plain = {0, 0, 4000, 0};
        SIZE size;
        metrics.size = sizeof metrics;
        SystemParametersInfoA(0x29, sizeof metrics, &metrics, 0);
        SelectObject(dc, CreateFontIndirectA(&metrics.caption));
        GetTextExtentPoint32A(dc, text, at, &size);
        number("cap=", size.cx);
        metrics.message.height = -11;
        SelectObject(dc, CreateFontIndirectA(&metrics.message));
        DrawTextA(dc, text, -1, &plain, 0x2c50);
        number(" text=", plain.right);
        number(",", plain.bottom);
        put("\r\n");
        ReleaseDC(NULL, dc);
    }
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
    measure();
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
    {
        WNDCLASSA class = {0};
        class.proc = owner_proc;
        class.class_name = "owner";
        RegisterClassA(&class);
    }
    owned_by = CreateWindowExA(0, "owner", "Owner", 0x10cf0000, 10, 10, 300, 200, NULL, NULL, NULL, NULL);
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
