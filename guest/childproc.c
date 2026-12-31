/*
 * 子プロセスのゲスト (kernel32 の CreateProcessA・GetExitCodeProcess と、プロセスをまたぐ SendMessageA・PostMessageA)。
 * 同じ実行ファイルを引数 "child <hwnd>" で子として起こす。Inno Setup の起動役 (体験版 c02c) は子 (setup.tmp) を起こし、
 * 子が起動役の隠れたウィンドウへメッセージを送る。
 *
 * 親の行:
 * - create.*: CreateProcessA の答え・最後のエラー・PROCESS_INFORMATION の各値が 0 でないか、子の番号が自分と違うか。
 * - exit.before: 子が名前付きのイベントを待つ間の GetExitCodeProcess (答えと終了コード)。
 * - proc.N: 親のウィンドウの手続きが受けた子からのメッセージ (message wParam lParam、送られたものか)。送られたものの
 *   wParam の欄は、子の GetCommandLineA の長さが渡したコマンドラインの長さと同じなら 1。
 * - wait.process・wait.thread・exit.after・exitthread.after: 子が終わった後の待ちと終了コード。
 * - missing.*: 無い実行ファイルの CreateProcessA。
 * - close.*: ハンドルを閉じた答え。
 *
 * 子は最後のエラーや出力を書かない (標準出力を受け継がない)。調べたことは送るメッセージの値と終了コードで返す。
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
IMPORT HANDLE WINAPI OpenEventA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT BOOL WINAPI InSendMessage(void);

#define MARK 1234u
#define WM_APP 0x8000u
#define EVENT_ALL_ACCESS 0x1F0003u
#define GO "sake.childproc.go"
#define CHILD_EXIT 7u
#define SENT_REPLY 0x55u

static char self[260];
static char command[400];
static DWORD seen;
static DWORD command_length;
static BOOL posted;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_APP || msg == WM_APP + 1) {
        put("proc.");
        put_hex(seen++);
        put("=");
        put_hex(msg);
        put(" ");
        /* 送られたものの wParam は子の GetCommandLineA の長さ。渡した長さと同じかだけを書く (道筋で変わる)。 */
        put_hex(msg == WM_APP + 1 ? (DWORD)(wparam == command_length) : (DWORD)wparam);
        put(" ");
        put_hex((DWORD)lparam);
        put(" sent=");
        put_hex(InSendMessage() ? 1u : 0u);
        put("\r\n");
        if (msg == WM_APP) {
            posted = TRUE;
            return 0;
        }
        return SENT_REPLY;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void append(char *to, DWORD *at, const char *text) {
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        to[(*at)++] = text[i];
    }
    to[*at] = 0;
}

static void append_hex(char *to, DWORD *at, DWORD value) {
    int i;
    for (i = 0; i < 8; i++) {
        DWORD nibble = (value >> (28 - 4 * i)) & 0xFu;
        to[(*at)++] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
    }
    to[*at] = 0;
}

/* "child " の後ろの 8 桁の 16 進数。無ければ 0。 */
static const char *child_argument(const char *line) {
    DWORD i;
    for (i = 0; line[i] != 0; i++) {
        if (line[i] == ' ' && line[i + 1] == 'c' && line[i + 2] == 'h' && line[i + 3] == 'i' && line[i + 4] == 'l' &&
            line[i + 5] == 'd' && line[i + 6] == ' ') {
            return line + i + 7;
        }
    }
    return NULL;
}

static DWORD parse_hex(const char *text) {
    DWORD value = 0;
    int i;
    for (i = 0; i < 8; i++) {
        char c = text[i];
        value = (value << 4) | (DWORD)(c <= '9' ? c - '0' : c - 'a' + 10);
    }
    return value;
}

static void child(const char *argument) {
    HWND parent = (HWND)(__SIZE_TYPE__)parse_hex(argument);
    HANDLE go = OpenEventA(EVENT_ALL_ACCESS, FALSE, GO);
    LRESULT reply = SendMessageA(parent, WM_APP + 1, length(GetCommandLineA()), 0x1234);
    PostMessageA(parent, WM_APP, reply, go != NULL ? 1 : 0);
    WaitForSingleObject(go, 10000);
    ExitProcess(CHILD_EXIT);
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
    HWND win;
    HANDLE go;
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    DWORD at = 0;
    DWORD code;
    BOOL done;
    const char *argument = child_argument(GetCommandLineA());
    if (argument != NULL) {
        child(argument);
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childproc: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "childproc";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "childproc", "childproc", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    go = CreateEventA(NULL, TRUE, FALSE, GO);

    GetModuleFileNameA(NULL, self, sizeof self);
    append(command, &at, "\"");
    append(command, &at, self);
    append(command, &at, "\" child ");
    append_hex(command, &at, (DWORD)(__SIZE_TYPE__)win);
    command_length = at;

    startup.cb = sizeof startup;
    SetLastError(MARK);
    done = CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info);
    result("create", (DWORD)done);
    /* 子を起こせなければ子のメッセージは来ないので、待つ輪へ入らない。 */
    posted = !done;
    line("create.process", info.process != NULL);
    line("create.thread", info.thread != NULL);
    line("create.process_id", info.process_id != 0 && info.process_id != GetCurrentProcessId());
    line("create.thread_id", info.thread_id != 0);

    code = 0;
    SetLastError(MARK);
    done = GetExitCodeProcess(info.process, &code);
    result("exit.before", (DWORD)done);
    line("exit.before.code", code);

    while (!posted) {
        MSG m;
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&m);
        }
        if (!posted) {
            Sleep(5);
        }
    }

    SetEvent(go);
    SetLastError(MARK);
    result("wait.process", WaitForSingleObject(info.process, 10000));
    result("wait.thread", WaitForSingleObject(info.thread, 10000));
    code = 0;
    SetLastError(MARK);
    done = GetExitCodeProcess(info.process, &code);
    result("exit.after", (DWORD)done);
    line("exit.after.code", code);
    code = 0;
    SetLastError(MARK);
    done = GetExitCodeThread(info.thread, &code);
    result("exitthread.after", (DWORD)done);
    line("exitthread.after.code", code);
    result("wait.again", WaitForSingleObject(info.process, 0));
    SetLastError(MARK);
    result("close.process", (DWORD)CloseHandle(info.process));
    SetLastError(MARK);
    result("close.thread", (DWORD)CloseHandle(info.thread));

    {
        static char missing[] = "sake-childproc-missing.exe";
        PROCESS_INFORMATION none = {0};
        SetLastError(MARK);
        done = CreateProcessA(NULL, missing, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &none);
        result("missing", (DWORD)done);
        line("missing.process", none.process != NULL);
    }

    DestroyWindow(win);
    CloseHandle(go);
    put("childproc: end\r\n");
    ExitProcess(42);
}
