/*
 * 見えているモーダルのダイアログの中で、体験版 206195984562 (WinRAR の自己解凍書庫) が「インストール」を押されてから最初のファイルを
 * 解凍し始めるまでにすることの、メッセージの順と絵 (user32 の EnableWindow・DestroyWindow・ShowWindow・SetFocus と、riched32 の
 * RICHEDIT)。
 *
 * ダイアログは guest/dlgstart.c と同じもので、体験版と同じ所に隠した RichEdit (103) を足す。見せた後で説明の欄に見えるひ孫のウィンドウを
 * 作り、ボタン 1 を押して離す。WM_COMMAND の中で、RichEdit を空にしてフォーカスを当て、参照のボタン・コンボボックス・ボタン 1 を止め、
 * 説明の欄を壊して RichEdit を見せ、末尾に一行足し、進み具合を変える。体験版と同じく、間でメッセージを一つずつ取り出す。
 */
#include "startdlg.h"

IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT UINT WINAPI GetDlgItemTextA(HWND hwnd, int id, char *text, int most);
IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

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

static int stage;
static HWND rich;
static HWND view;

static LRESULT CALLBACK view_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    heard("view", hwnd, msg, wparam, lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static DWORD send(const char *name, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD answer;
    put(name);
    put(".call\r\n");
    answer = (DWORD)SendMessageA(hwnd, msg, wparam, lparam);
    line(name, answer);
    return answer;
}

/* 体験版の、メッセージを一つだけ取り出す関数 (0x402A7C)。取り出したか。 */
static int pump_one(void) {
    MSG msg;
    if (!PeekMessageA(&msg, NULL, 0, 0, 0) || !GetMessageA(&msg, NULL, 0, 0)) {
        return 0;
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

static void enable(const char *name, int id) {
    put(name);
    put(".call\r\n");
    line(name, (DWORD)EnableWindow(GetDlgItem(dialog, id), 0));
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
    put("\r\n");
    format.charset = 0;
    format.mask = CFM_BOLD;
    send("format.set", rich, EM_SETCHARFORMAT, SCF_SELECTION, (LPARAM)&format);
    send("append", rich, EM_REPLACESEL, 0, (LPARAM)text);
    send("tail", rich, EM_SETSEL, TAIL, TAIL);
    send("break", rich, EM_REPLACESEL, 0, (LPARAM)"\r\n");
}

static void look(const char *name) {
    pixels(dialog, name);
    pump();
    pixels(dialog, name);
}

static void progress(int pos) {
    line("progress.was", (DWORD)SendMessageA(GetDlgItem(dialog, 104), PBM_SETPOS, (WPARAM)pos, 0));
    pixels(dialog, "progress");
    pump_one();
}

static void pressed(void) {
    char text[64];
    state("pressed");
    line("text", GetDlgItemTextA(dialog, 101, text, sizeof text));
    send("all", rich, EM_SETSEL, 0, -1);
    send("clear", rich, EM_REPLACESEL, 0, (LPARAM)"");
    put("focus.call\r\n");
    put("focus.was=");
    word((DWORD)SetFocus(rich));
    put("\r\n");
    state("focused");
    enable("browse", 102);
    enable("combo", 101);
    enable("install", 1);
    state("disabled");
    pixels(dialog, "disabled.now");
    put("destroy.call\r\n");
    line("destroy", (DWORD)DestroyWindow(host));
    put("show.call\r\n");
    line("show", (DWORD)ShowWindow(rich, 5));
    pixels(dialog, "shown.now");
    send("all", rich, EM_SETSEL, 0, -1);
    send("clear", rich, EM_REPLACESEL, 0, (LPARAM)"");
    add_line("Extracting sake\\bgm.fpk");
    look("line");
    state("line");
    line("lines", (DWORD)SendMessageA(rich, EM_GETLINECOUNT, 0, 0));
    line("length", (DWORD)SendMessageA(rich, 0x000Eu, 0, 0));
    progress(0);
    progress(1);
    progress(7);
    progress(7);
    progress(33);
    progress(100);
    look("end");
}

static void idle(void) {
    stage++;
    put("idle ");
    put_hex((DWORD)stage);
    put("\r\n");
    if (stage == 1) {
        view = CreateWindowExA(0, "SakeView", NULL, 0x56000000u, 0, 0, 461, 198, shell, NULL, GetModuleHandleA(NULL), NULL);
    } else if (stage == 2) {
        pixels(dialog, "view");
        button(WM_LBUTTONDOWN);
    } else if (stage == 3) {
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
        rich = CreateWindowExA(0, "RichEdit", "", 0x50a10844u, 129, 15, 463, 198, hwnd, (HMENU)103, GetModuleHandleA(NULL), NULL);
        SetWindowPos(rich, GetDlgItem(hwnd, 105), 0, 0, 0, 0, 0x203);
        SendMessageA(rich, 0x0030u, (WPARAM)SendMessageA(hwnd, 0x0031u, 0, 0), 0);
        SendMessageA(rich, EM_EXLIMITTEXT, 0, 0x400000);
        ShowWindow(rich, 0);
        prepare();
        state("prepared");
        SetTimer(hwnd, 1, 200, NULL);
        put("init.end\r\n");
        return 1;
    }
    if (msg == WM_COMMAND && wparam == 1u) {
        KillTimer(hwnd, 1);
        pressed();
        line("end", (DWORD)EndDialog(hwnd, 77));
        return 1;
    }
    return 0;
}

void entry(void) {
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sfxpress: start\r\n");
    GetSystemMetrics(0);
    InitCommonControls();
    line("riched32", (DWORD)(LoadLibraryA("riched32.dll") != NULL));
    line("host", (DWORD)(register_class("SakeHost", host_proc, (HBRUSH)6) != 0));
    line("shell", (DWORD)(register_class("SakeShell", shell_proc, NULL) != 0));
    line("view", (DWORD)(register_class("SakeView", view_proc, NULL) != 0));
    line("font", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    SetCursorPos(5, 5);
    logging = 1;
    line("result", (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), "STARTDLG", NULL, dialog_proc, 0));
    put("sfxpress: end\r\n");
    ExitProcess(42);
}
