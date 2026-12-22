/*
 * クラスはプロセスごと (user32 の RegisterClassA・GetClassInfoA と、システムのクラス STATIC の手続き)。体験版 c02c は
 * 起動役 (trial.exe) と管理者に上げて起こし直した同じ trial.exe が、どちらも親の無い STATIC を作って手続きを差し替える。
 *
 * 親: クラス "sake.childclass" を登録して親の無い STATIC を作ってから、同じ実行ファイルを引数 "child" で子として起こす。
 * 子の終了コードと、親が自分で GetClassInfoA した答えを書く。
 * 子: 親が登録したクラスを GetClassInfoA で尋ね (答えと最後のエラー)、自分の親の無い STATIC を作って手続きを差し替え、
 * WM_SETTEXT・WM_GETTEXTLENGTH を送る。調べたことを終了コードの各ビットで返す:
 * - 0x01: GetClassInfoA が TRUE を返した
 * - 0x02: 最後のエラーが ERROR_CLASS_DOES_NOT_EXIST (1411)
 * - 0x04: WM_SETTEXT の答えが TRUE
 * - 0x08: WM_GETTEXTLENGTH の答えが 3
 * - 0x10: 差し替えた手続きが WM_SETTEXT を受けた
 * - 0x20: 差し替える前の手続き (CallWindowProcA で呼ぶ) が 0 でない
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef struct {
    DWORD cb;
    LPCSTR reserved;
    LPCSTR desktop;
    LPCSTR title;
    DWORD x, y, x_size, y_size, x_chars, y_chars, fill, flags;
    unsigned short show, reserved2;
    unsigned char *reserved3;
    HANDLE input, output, error;
} STARTUPINFOA;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} PROCESS_INFORMATION;

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *wc);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define MARK 1234u
#define GWL_WNDPROC (-4)
#define WM_SETTEXT 0x000Cu
#define WM_GETTEXTLENGTH 0x000Eu
#define CLASS_DOES_NOT_EXIST 1411u
#define CLASS "sake.childclass"

static char self[260];
static char command[400];
static WNDPROC old_proc;
static BOOL saw_settext;

static LRESULT CALLBACK own(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK sub(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_SETTEXT) {
        saw_settext = TRUE;
    }
    return CallWindowProcA(old_proc, hwnd, msg, wparam, lparam);
}

static void append(char *to, DWORD *at, const char *text) {
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        to[(*at)++] = text[i];
    }
    to[*at] = 0;
}

static BOOL is_child(const char *line) {
    DWORD i;
    for (i = 0; line[i] != 0; i++) {
        if (line[i] == ' ' && line[i + 1] == 'c' && line[i + 2] == 'h' && line[i + 3] == 'i' && line[i + 4] == 'l' &&
            line[i + 5] == 'd' && line[i + 6] == 0) {
            return TRUE;
        }
    }
    return FALSE;
}

static void child(void) {
    WNDCLASSA wc = {0};
    DWORD code = 0;
    BOOL got;
    HWND win;
    SetLastError(MARK);
    got = GetClassInfoA(GetModuleHandleA(NULL), CLASS, &wc);
    if (got) {
        code |= 0x01u;
    }
    if (GetLastError() == CLASS_DOES_NOT_EXIST) {
        code |= 0x02u;
    }
    win = CreateWindowExA(0, "STATIC", "child", 0, 0, 0, 0, 0, NULL, NULL, GetModuleHandleA(NULL), NULL);
    old_proc = (WNDPROC)SetWindowLongA(win, GWL_WNDPROC, (LONG)sub);
    if (old_proc != NULL) {
        code |= 0x20u;
    }
    if (SendMessageA(win, WM_SETTEXT, 0, (LPARAM) "abc") == TRUE) {
        code |= 0x04u;
    }
    if (SendMessageA(win, WM_GETTEXTLENGTH, 0, 0) == 3) {
        code |= 0x08u;
    }
    if (saw_settext) {
        code |= 0x10u;
    }
    ExitProcess(code);
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc = {0};
    WNDCLASSA again = {0};
    HWND control;
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    DWORD at = 0;
    DWORD code = 0;
    BOOL done;
    if (is_child(GetCommandLineA())) {
        child();
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childclass: start\r\n");
    wc.proc = own;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = CLASS;
    RegisterClassA(&wc);
    control = CreateWindowExA(0, "STATIC", "parent", 0, 0, 0, 0, 0, NULL, NULL, wc.instance, NULL);
    SetLastError(MARK);
    /* 答えはクラスのアトム (登録のたびに違う) なので、0 でないかだけを書く。 */
    result("parent.info.nonzero", (DWORD)(GetClassInfoA(wc.instance, CLASS, &again) != 0));
    line("parent.info.same_proc", again.proc == own);

    GetModuleFileNameA(NULL, self, sizeof self);
    append(command, &at, "\"");
    append(command, &at, self);
    append(command, &at, "\" child");
    startup.cb = sizeof startup;
    done = CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info);
    line("create", (DWORD)done);
    line("wait", WaitForSingleObject(info.process, 10000));
    GetExitCodeProcess(info.process, &code);
    line("child.code", code);
    CloseHandle(info.process);
    CloseHandle(info.thread);
    DestroyWindow(control);
    put("childclass: end\r\n");
    ExitProcess(42);
}
