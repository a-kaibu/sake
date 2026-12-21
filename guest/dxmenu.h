/*
 * 見えるモーダルのダイアログ (user32 の DialogBoxParamA) を問うゲスト (guest/dxmenu.c・dxmenuja.c・dxclick.c) の中身。体験版 4907 は起動の直後に、DS_CENTER の無い見える
 * ダイアログを出し、WM_INITDIALOG でコンボボックスに文字を足し、印を付け、使えない子を決め、画面の中ほどへ動かし、
 * 利用者がボタン 1 を押すのを待つ。guest/dxmenu.rc の STARTMENU はその並び (書体だけ試験の書体)。
 *
 * ダイアログの手続きの受けたメッセージを順に書く (ポインタの動きと当たりの問いは数が決まらないので書かない)。メッセージの列が
 * 空になる度 (WM_TIMER) に次の一つを行う: 描いた画素を読む、印のボタンを押す、ボタン 1 を押す (押して離すメッセージをボタンに送る)。
 * 画素は同じ色の続きと同じ行の続きをまとめて書く。
 *
 * 取り込む側が名前 GUEST_NAME と、REAL_INPUT (1 なら SendInput でポインタを動かして押す。0 ならボタンの待ち行列に置く) と、
 * PIXELS (画素を書くか)、SAKE_FONT (試験の書体を登録するか) を決める。
 */
#include "out.h"
#include "user.h"
#include "input.h"
#include "gdi.h"
#if SAKE_FONT
#include "sakedlg.h"
#endif

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI MapWindowPoints(HWND from, HWND to, POINT *points, UINT count);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int max);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT DWORD WINAPI GetSysColor(int index);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define WM_INITDIALOG 0x0110u
#define WM_COMMAND 0x0111u
#define WM_GETDLGCODE 0x0087u
#define DM_GETDEFID 0x0400u
#define CB_ADDSTRING 0x0143u
#define CB_GETCOUNT 0x0146u
#define CB_GETCURSEL 0x0147u
#define CB_GETLBTEXT 0x0148u
#define CB_GETLBTEXTLEN 0x0149u
#define CB_INSERTSTRING 0x014Au
#define CB_SETCURSEL 0x014Eu
#define BM_GETCHECK 0x00F0u
#define BM_SETCHECK 0x00F1u
#define BM_GETSTATE 0x00F2u
#define MARK 1234u
#define MOST_WIDE 700
#define MOST_HIGH 500

static HWND dialog;
static int stage;
static int waiting;

/* ハンドルかポインタの語の名前。 */
static void word(DWORD value) {
    HWND hwnd = (HWND)value;
    if (dialog != NULL && hwnd == dialog) {
        put("dlg");
    } else if (value > 0xFFFFu && IsWindow(hwnd)) {
        if (GetParent(hwnd) == dialog) {
            put("c");
            put_hex((DWORD)GetDlgCtrlID(hwnd));
        } else {
            put("window");
        }
    } else if (value >= 0xC000u && value <= 0xFFFFu) {
        put("reg");
    } else if (value <= 0xFFFFu) {
        put_hex(value);
    } else {
        put("big");
    }
}

static void screen_rect(const char *name, HWND hwnd) {
    RECT r;
    GetWindowRect(hwnd, &r);
    put(name);
    put("=");
    put_hex((DWORD)r.left);
    put(",");
    put_hex((DWORD)r.top);
    put(",");
    put_hex((DWORD)(r.right - r.left));
    put(",");
    put_hex((DWORD)(r.bottom - r.top));
    put("\r\n");
}

static void children(void) {
    HWND child = GetWindow(dialog, 5);
    while (child != NULL) {
        HWND inner = GetWindow(child, 5);
        RECT r;
        char text[64];
        GetClassNameA(child, text, sizeof text);
        put("child ");
        put_hex((DWORD)GetDlgCtrlID(child));
        put(" ");
        put(text);
        put(" style=");
        put_hex((DWORD)GetWindowLongA(child, -16));
        put(" ex=");
        put_hex((DWORD)GetWindowLongA(child, -20));
        GetWindowRect(child, &r);
        MapWindowPoints(NULL, dialog, (POINT *)&r, 2);
        put(" rect=");
        put_hex((DWORD)r.left);
        put(",");
        put_hex((DWORD)r.top);
        put(",");
        put_hex((DWORD)r.right);
        put(",");
        put_hex((DWORD)r.bottom);
        put(" code=");
        put_hex((DWORD)SendMessageA(child, WM_GETDLGCODE, 0, 0));
        put(" inner=");
        put_hex((DWORD)(inner != NULL));
        GetWindowTextA(child, text, sizeof text);
        put(" text=");
        put(text);
        put("\r\n");
        child = GetWindow(child, 2);
    }
}

/* WINDOWPOS の位置・大きさ・旗と、後ろの窓があるか。 */
static void position(const WINDOWPOS *pos) {
    put(" pos=");
    put_hex((DWORD)pos->x);
    put(",");
    put_hex((DWORD)pos->y);
    put(",");
    put_hex((DWORD)pos->cx);
    put(",");
    put_hex((DWORD)pos->cy);
    put(" flags=");
    put_hex(pos->flags);
    put(" after=");
    put_hex((DWORD)(pos->insert_after != NULL));
}

/* ダイアログのクライアントの画素。行ごとに「色*数」を並べ、前の行と同じ行は数だけにする。 */
static void pixels(const char *name) {
    static DWORD last[MOST_WIDE];
    BITMAPINFO256 info;
    RECT client;
    DWORD *bits = NULL;
    HDC screen = GetDC(dialog);
    HDC memory = CreateCompatibleDC(screen);
    HBITMAP bitmap;
    HGDIOBJ was;
    DWORD x, y, wide, high, same = 0;
    unsigned char *raw = (unsigned char *)&info;
    GetClientRect(dialog, &client);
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
    BitBlt(memory, 0, 0, (int)wide, (int)high, screen, 0, 0, 0x00CC0020u);
    GdiFlush();
    put("pixels ");
    put(name);
    put(" ");
    put_hex(wide);
    put(",");
    put_hex(high);
    put("\r\n");
    for (y = 0; y < high && wide <= MOST_WIDE; y++) {
        const DWORD *row = bits + y * wide;
        DWORD differs = y == 0;
        for (x = 0; x < wide; x++) {
            differs |= (row[x] ^ last[x]) & 0xFFFFFFu;
            last[x] = row[x];
        }
        if (differs == 0) {
            same++;
            continue;
        }
        if (same != 0) {
            line(" same", same);
            same = 0;
        }
        x = 0;
        while (x < wide) {
            DWORD color = row[x] & 0xFFFFFFu;
            DWORD run = 0;
            char text[32];
            int n = 0, k;
            while (x < wide && (row[x] & 0xFFFFFFu) == color) {
                run++;
                x++;
            }
            text[n++] = ' ';
            for (k = 20; k >= 0; k -= 4) {
                DWORD nibble = color >> k & 15u;
                text[n++] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
            }
            text[n++] = '*';
            if (run >= 100) {
                text[n++] = (char)('0' + run / 100);
            }
            if (run >= 10) {
                text[n++] = (char)('0' + run / 10 % 10);
            }
            text[n++] = (char)('0' + run % 10);
            text[n] = 0;
            put(text);
        }
        put("\r\n");
    }
    line(" same", same);
    SelectObject(memory, was);
    DeleteObject(bitmap);
    DeleteDC(memory);
    ReleaseDC(dialog, screen);
}

static void combo(int id) {
    static const char *names[] = {"640x480", "800x600", "1024x768"};
    HWND box = GetDlgItem(dialog, id);
    char text[64];
    int i;
    put("combo ");
    put_hex((DWORD)id);
    put("\r\n");
    SetLastError(MARK);
    line(" count", (DWORD)SendMessageA(box, CB_GETCOUNT, 0, 0));
    line(" cursel", (DWORD)SendMessageA(box, CB_GETCURSEL, 0, 0));
    line(" error", GetLastError());
    for (i = 0; i < 3; i++) {
        line(" add", (DWORD)SendMessageA(box, CB_ADDSTRING, 0, (LPARAM)names[i]));
    }
    line(" error", GetLastError());
    line(" count", (DWORD)SendMessageA(box, CB_GETCOUNT, 0, 0));
    line(" cursel", (DWORD)SendMessageA(box, CB_GETCURSEL, 0, 0));
    for (i = -1; i < 4; i++) {
        text[0] = 'x';
        text[1] = 0;
        put(" item len=");
        put_hex((DWORD)SendMessageA(box, CB_GETLBTEXTLEN, (WPARAM)i, 0));
        put(" got=");
        put_hex((DWORD)SendMessageA(box, CB_GETLBTEXT, (WPARAM)i, (LPARAM)text));
        put(" ");
        put(text);
        put("\r\n");
    }
    line(" error", GetLastError());
    line(" set.out", (DWORD)SendMessageA(box, CB_SETCURSEL, 9, 0));
    line(" error", GetLastError());
    SetLastError(MARK);
    line(" cursel", (DWORD)SendMessageA(box, CB_GETCURSEL, 0, 0));
    line(" set", (DWORD)SendMessageA(box, CB_SETCURSEL, 1, 0));
    line(" cursel", (DWORD)SendMessageA(box, CB_GETCURSEL, 0, 0));
    line(" textlen", (DWORD)GetWindowTextA(box, text, sizeof text));
    put(" text=");
    put(text);
    put("\r\n");
    line(" error", GetLastError());
}

static void prepare(void) {
    HWND check = GetDlgItem(dialog, 1101);
    HWND other = GetDlgItem(dialog, 1102);
    RECT r;
    screen_rect("created", dialog);
    line("style", (DWORD)GetWindowLongA(dialog, -16));
    line("ex", (DWORD)GetWindowLongA(dialog, -20));
    line("visible", (DWORD)IsWindowVisible(dialog));
    line("active", (DWORD)(GetActiveWindow() == dialog));
    children();
    line("defid", (DWORD)SendMessageA(dialog, DM_GETDEFID, 0, 0));
    combo(1006);
    combo(1007);
    SetLastError(MARK);
    line("check", (DWORD)SendMessageA(check, BM_GETCHECK, 0, 0));
    line("check.set", (DWORD)SendMessageA(check, BM_SETCHECK, 1, 0));
    line("check", (DWORD)SendMessageA(check, BM_GETCHECK, 0, 0));
    line("check.style", (DWORD)GetWindowLongA(check, -16));
    line("check.clear", (DWORD)SendMessageA(check, BM_SETCHECK, 0, 0));
    line("check.style", (DWORD)GetWindowLongA(check, -16));
    line("other.set", (DWORD)SendMessageA(other, BM_SETCHECK, 1, 0));
    line("state", (DWORD)SendMessageA(other, BM_GETSTATE, 0, 0));
    line("enable.combo", (DWORD)EnableWindow(GetDlgItem(dialog, 1007), FALSE));
    line("enable.other", (DWORD)EnableWindow(other, FALSE));
    line("enabled", (DWORD)IsWindowEnabled(other));
    line("error", GetLastError());
    GetWindowRect(dialog, &r);
    line("move", (DWORD)SetWindowPos(dialog, NULL, 200, 150, 0, 0, MOVE_FLAGS));
    line("move.error", GetLastError());
    screen_rect("moved", dialog);
}

#if REAL_INPUT
static void mouse(DWORD flags) {
    INPUT input;
    input.type = INPUT_MOUSE;
    input.u.mi.dx = 0;
    input.u.mi.dy = 0;
    input.u.mi.mouse_data = 0;
    input.u.mi.flags = flags;
    input.u.mi.time = 0;
    input.u.mi.extra = 0;
    SendInput(1, &input, (int)sizeof input);
}
#endif

/* ボタン `id` の中ほどで左ボタンを押す (`down`) か離す。 */
static void button(int id, int down) {
    HWND target = GetDlgItem(dialog, id);
    RECT r;
#if REAL_INPUT
    if (down) {
        GetWindowRect(target, &r);
        SetCursorPos((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    }
    mouse(down ? MOUSEEVENTF_LEFTDOWN : MOUSEEVENTF_LEFTUP);
#else
    LPARAM at;
    GetClientRect(target, &r);
    at = (LPARAM)(((DWORD)(r.bottom / 2) << 16) | (DWORD)(r.right / 2));
    PostMessageA(target, down ? WM_LBUTTONDOWN : WM_LBUTTONUP, down ? 1 : 0, at);
#endif
}

static void after_click(int id) {
    HWND target = GetDlgItem(dialog, id);
    line("check", (DWORD)SendMessageA(target, BM_GETCHECK, 0, 0));
    line("check.state", (DWORD)SendMessageA(target, BM_GETSTATE, 0, 0));
    line("button.style", (DWORD)GetWindowLongA(target, -16));
    line("default.style", (DWORD)GetWindowLongA(GetDlgItem(dialog, 1), -16));
    line("active", (DWORD)(GetActiveWindow() == dialog));
    line("foreground", (DWORD)(GetForegroundWindow() == dialog));
    put("focus=");
    word((DWORD)GetFocus());
    put("\r\n");
    line("defid", (DWORD)SendMessageA(dialog, DM_GETDEFID, 0, 0));
}

static void show(const char *name) {
    if (PIXELS) {
        pixels(name);
    }
}

static void idle(void) {
    if (waiting) {
        return;
    }
    stage++;
    put("idle ");
    put_hex((DWORD)stage);
    put("\r\n");
    if (stage == 1) {
        line("visible", (DWORD)IsWindowVisible(dialog));
        line("style", (DWORD)GetWindowLongA(dialog, -16));
        line("active", (DWORD)(GetActiveWindow() == dialog));
        line("foreground", (DWORD)(GetForegroundWindow() == dialog));
        put("focus=");
        word((DWORD)GetFocus());
        put("\r\n");
        line("face", GetSysColor(15));
        show("first");
#if REAL_INPUT
        /* 他のアプリのウィンドウの後ろに出たダイアログを、活性化せずに一番前へ出す。 */
        SetLastError(MARK);
        line("topmost", (DWORD)SetWindowPos(dialog, (HWND)-1, 0, 0, 0, 0, 0x0013u));
        line("topmost.error", GetLastError());
        line("ex", (DWORD)GetWindowLongA(dialog, -20));
#endif
        button(1101, 1);
    } else if (stage == 2) {
        after_click(1101);
        show("check.down");
        waiting = 1;
        button(1101, 0);
    } else if (stage == 3) {
        after_click(1101);
        show("checked");
        waiting = 1;
        button(2, 1);
        button(2, 0);
    } else if (stage == 4) {
        after_click(2);
        show("closed");
        button(1, 1);
    } else if (stage == 5) {
        after_click(1);
        show("down");
        waiting = 1;
        button(1, 0);
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    int first = dialog == NULL;
    dialog = hwnd;
    if (first) {
        put("first\r\n");
    }
    if (msg == WM_TIMER) {
        idle();
        return 0;
    }
    /* ポインタの動きと当たりの問い、道具が外から送る問い (WM_GETICON・WM_GETOBJECT) は数が決まらない。 */
    if ((msg == WM_SETCURSOR && (!REAL_INPUT || (DWORD)lparam >> 16 == WM_MOUSEMOVE)) || msg == WM_NCHITTEST || msg == WM_MOUSEMOVE || msg == 0x00A0u || msg == 0x02A2u || msg == WM_GETICON ||
        msg == 0x003Du || msg == 0x0060u || msg >= 0xC000u) {
        return 0;
    }
#if REAL_INPUT
    /* 押している間に届くポインタの動きの描き直し (WM_CTLCOLOR*) は、届く時が決まらない。 */
    if (msg >= 0x0132u && msg <= 0x0138u) {
        return 0;
    }
#endif
    put("msg ");
    put_hex(msg);
    put(" ");
    word(wparam);
    put(" ");
    /* WM_ACTIVATEAPP の、他のアプリのスレッドの番号は機械による。 */
    if (msg == 0x001Cu) {
        put("thread");
    } else if (msg == WM_SETCURSOR || msg == WM_MOUSEACTIVATE) {
        put_hex((DWORD)lparam);
    } else {
        word((DWORD)lparam);
    }
    put(" visible=");
    put_hex((DWORD)IsWindowVisible(hwnd));
    if (msg == WM_WINDOWPOSCHANGING || msg == WM_WINDOWPOSCHANGED) {
        position((const WINDOWPOS *)lparam);
    }
    put("\r\n");
    if (msg == WM_INITDIALOG) {
        prepare();
        SetTimer(hwnd, 1, 200, NULL);
        put("init.end\r\n");
        return 1;
    }
    if (msg == WM_COMMAND && (wparam & 0xFFFFu) != 1u) {
        waiting = 0;
    }
    if (msg == WM_COMMAND && (wparam & 0xFFFFu) == 1u) {
        SetLastError(MARK);
        line("end", (DWORD)EndDialog(hwnd, 77));
        line("end.error", GetLastError());
        line("end.visible", (DWORD)IsWindowVisible(hwnd));
        return 1;
    }
    return 0;
}

void entry(void) {
    LRESULT got;
#if SAKE_FONT
    DWORD fonts = 0;
#endif
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(GUEST_NAME ": start\r\n");
    GetSystemMetrics(0);
#if SAKE_FONT
    line("font", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
#endif
    SetCursorPos(5, 5);
    line("input", take_last_input());
    SetLastError(MARK);
    got = DialogBoxParamA(GetModuleHandleA(NULL), "STARTMENU", NULL, proc, 0x1234);
    line("result", (DWORD)got);
    line("result.error", GetLastError());
    line("alive", (DWORD)IsWindow(dialog));
#if REAL_INPUT
    /* 最後の入力がマウスのままだと、次のゲストのダイアログが WM_UPDATEUISTATE を受ける。 */
    line("input", take_last_input());
#endif
    put(GUEST_NAME ": end\r\n");
    ExitProcess(42);
}
