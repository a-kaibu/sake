/*
 * WM_INITDIALOG の中で孫のウィンドウがフォーカスを得た (隠れたまま活性になった) 後で見せるモーダルのダイアログの、メッセージの順と絵
 * (user32 の DialogBoxParamA)。体験版 206195984562 (WinRAR の自己解凍書庫) の STARTDLG は、説明の HTML の部品がフォーカスを持ったまま見える。
 * 見せる前に前面にしておく。
 *
 * メッセージの列が空になる度 (WM_TIMER) に次の一つを行う: 描いた画素を読む、進み具合を変えて読む、文字を替えて読む、ボタン 1 を押して離す。
 */
#include "dlgscreen.h"
#include "input.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT void WINAPI InitCommonControls(void);

#define WM_INITDIALOG 0x0110u
#define WM_COMMAND 0x0111u
#define DM_GETDEFID 0x0400u
#define EM_GETSEL 0x00B0u
#define PBM_SETPOS 0x0402u
#define STM_SETIMAGE 0x0172u
#define MARK 1234u

static HWND dialog;
static HWND host;
static HWND shell;
static int stage;
static int logging;

/* ハンドルかポインタの語の名前。 */
static void word(DWORD value) {
    HWND hwnd = (HWND)value;
    if (hwnd != NULL && hwnd == dialog) {
        put("dlg");
    } else if (hwnd != NULL && hwnd == host) {
        put("host");
    } else if (hwnd != NULL && hwnd == shell) {
        put("shell");
    } else if (value <= 0xFFFFu) {
        put_hex(value);
    } else if (IsWindow(hwnd)) {
        put(GetParent(hwnd) == dialog ? "c" : "inner");
        put_hex((DWORD)GetDlgCtrlID(hwnd));
    } else {
        put("big");
    }
}

/* 道具が外から送る問い、ポインタの動き、IME の有無や最後の入力で変わるものは書かない。 */
static int quiet(UINT msg) {
    return !logging || msg == WM_TIMER || msg == WM_SETCURSOR || msg == WM_NCHITTEST || msg == WM_MOUSEMOVE || msg == 0x00A0u || msg == 0x02A2u ||
           msg == WM_GETICON || msg == 0x003Du || msg == 0x0060u || msg == 0x0128u || msg == 0x0282u || msg >= 0xC000u;
}

static void heard(const char *who, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (quiet(msg)) {
        return;
    }
    put(who);
    put(" ");
    put_hex(msg);
    put(" ");
    word(wparam);
    put(" ");
    if (msg == 0x001Cu) {
        put("thread");
    } else {
        word((DWORD)lparam);
    }
    put(" visible=");
    put_hex((DWORD)IsWindowVisible(hwnd));
    if (msg == WM_WINDOWPOSCHANGING || msg == WM_WINDOWPOSCHANGED) {
        position((const WINDOWPOS *)lparam);
    }
    put("\r\n");
}

static LRESULT CALLBACK host_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    heard("host", hwnd, msg, wparam, lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK shell_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    heard("shell", hwnd, msg, wparam, lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 左の像: 縦に変わる色の 93 × 120 のビットマップ。 */
static HBITMAP picture(void) {
    BITMAPINFO256 info;
    unsigned char *raw = (unsigned char *)&info;
    DWORD *bits = NULL;
    HBITMAP bitmap;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        raw[i] = 0;
    }
    *(DWORD *)&raw[0] = 40;
    *(LONG *)&raw[4] = 93;
    *(LONG *)&raw[8] = -120;
    *(DWORD *)&raw[12] = 1u | 32u << 16;
    bitmap = CreateDIBSection(NULL, &info, 0, (LPVOID *)&bits, NULL, 0);
    for (i = 0; i < 93u * 120u; i++) {
        bits[i] = 0x102030u + (i / 93u / 30u) * 0x202020u;
    }
    return bitmap;
}

static HWND window(LPCSTR class_name, DWORD style, int x, int y, HWND parent) {
    return CreateWindowExA(0, class_name, NULL, style, x, y, 461, 198, parent, NULL, GetModuleHandleA(NULL), NULL);
}

static void prepare(void) {
    SendMessageA(GetDlgItem(dialog, 105), STM_SETIMAGE, 0, (LPARAM)picture());
    SetWindowTextA(GetDlgItem(dialog, 101), "C:\\");
    host = window("SakeHost", 0x50000000u, 130, 15, dialog);
    shell = window("SakeShell", 0x56010000u, 0, 0, host);
    /*
     * 隠れたまま活性になるときのメッセージは guest/hidfocus.c と guest/dlgheld.c が確かめる。前面を取れるかは前のプロセスで変わる
     * (CI の実機は取れない) ので、書かずに前面にしておく (このプロセスが最後の入力を受けている)。
     */
    logging = 0;
    line("input", take_last_input());
    SetFocus(shell);
    line("front", (DWORD)SetForegroundWindow(dialog));
    logging = 1;
}

static void state(const char *name) {
    DWORD from = MARK, to = MARK;
    HWND edit = GetWindow(GetDlgItem(dialog, 101), 5u);
    put(name);
    put(" active=");
    put_hex((DWORD)(GetActiveWindow() == dialog));
    put(" foreground=");
    put_hex((DWORD)(GetForegroundWindow() == dialog));
    put(" focus=");
    word((DWORD)GetFocus());
    SendMessageA(edit, EM_GETSEL, (WPARAM)&from, (LPARAM)&to);
    put(" selected=");
    put_hex(from);
    put(",");
    put_hex(to);
    put(" default=");
    put_hex((DWORD)GetWindowLongA(GetDlgItem(dialog, 1), -16));
    put("\r\n");
    screen_rect("rect", dialog);
}

static void button(UINT msg) {
    RECT r;
    HWND target = GetDlgItem(dialog, 1);
    GetClientRect(target, &r);
    PostMessageA(target, msg, msg == WM_LBUTTONDOWN ? 1 : 0, (LPARAM)(((DWORD)(r.bottom / 2) << 16) | (DWORD)(r.right / 2)));
}

static void idle(void) {
    stage++;
    put("idle ");
    put_hex((DWORD)stage);
    put("\r\n");
    if (stage == 1) {
        state("shown");
        pixels(dialog, "shown");
    } else if (stage == 2) {
        line("progress", (DWORD)SendMessageA(GetDlgItem(dialog, 104), PBM_SETPOS, 40, 0));
        pixels(dialog, "progress.now");
    } else if (stage == 3) {
        pixels(dialog, "progress");
        SetWindowTextA(GetDlgItem(dialog, 102), "Other");
        SetWindowTextA(GetDlgItem(dialog, 101), "D:\\sake");
        state("text");
    } else if (stage == 4) {
        pixels(dialog, "text");
        button(WM_LBUTTONDOWN);
    } else if (stage == 5) {
        state("down");
        pixels(dialog, "down");
        button(WM_LBUTTONUP);
    }
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    dialog = hwnd;
    if (msg == WM_TIMER) {
        idle();
        return 0;
    }
    heard("dlg", hwnd, msg, wparam, lparam);
    if (msg == WM_INITDIALOG) {
        prepare();
        state("prepared");
        SetTimer(hwnd, 1, 200, NULL);
        put("init.end\r\n");
        return 1;
    }
    if (msg == WM_COMMAND && wparam == 1u) {
        line("end", (DWORD)EndDialog(hwnd, 77));
        return 1;
    }
    return 0;
}

static ATOM register_class(LPCSTR name, WNDPROC proc, HBRUSH background) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = background;
    wc.menu_name = NULL;
    wc.class_name = name;
    return RegisterClassA(&wc);
}

void entry(void) {
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgstart: start\r\n");
    GetSystemMetrics(0);
    InitCommonControls();
    line("host", (DWORD)(register_class("SakeHost", host_proc, (HBRUSH)6) != 0));
    line("shell", (DWORD)(register_class("SakeShell", shell_proc, NULL) != 0));
    line("font", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    SetCursorPos(5, 5);
    logging = 1;
    line("result", (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), "STARTDLG", NULL, dialog_proc, 0));
    put("dlgstart: end\r\n");
    ExitProcess(42);
}
