/*
 * 一度だけの初期化が続けられずにプロセスが終わることのゲスト (kernel32 の InitOnceExecuteOnce)。
 *
 * 同じ実行ファイルを引数 "child <番号> <hwnd>" で子として起こし、子の終了コードを書く。子は、ベクタ化された例外の
 * ハンドラ・SEH のハンドラ・処理されない例外のフィルタを置いてから InitOnceExecuteOnce を呼ぶ。呼ばれたものを、呼ばれた順に
 * 親のウィンドウへのメッセージで知らせ、親が一行ずつ書く (子は出力を書かない)。InitOnceExecuteOnce から戻れば、答え・
 * 最後のエラー・語も知らせる。
 */
#include "sehseen.h"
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

typedef DWORD(WINAPI *ONCE)(DWORD *once, LPVOID parameter, LPVOID *context);

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT LPVOID WINAPI AddVectoredExceptionHandler(DWORD first, Filter handler);
IMPORT LPVOID WINAPI AddVectoredContinueHandler(DWORD first, Filter handler);
IMPORT DWORD WINAPI SetErrorMode(DWORD mode);
IMPORT void WINAPI InitOnceInitialize(DWORD *once);
IMPORT BOOL WINAPI InitOnceExecuteOnce(DWORD *once, ONCE function, LPVOID parameter, LPVOID *context);
IMPORT BOOL WINAPI InitOnceBeginInitialize(DWORD *once, DWORD flags, BOOL *pending, LPVOID *context);
IMPORT BOOL WINAPI InitOnceComplete(DWORD *once, DWORD flags, LPVOID context);

#define WM_APP 0x8000u
#define QS_ALLINPUT 0x04FFu
/* SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX: 終わるときに問い合わせの窓を出さない。 */
#define SILENT 3u

/* 子が知らせるもの (WM_APP に足す番号)。 */
enum { CALLBACK_RAN, VECTORED, PARAMETER, PREVIOUS, CONTINUED, FRAMED, FILTERED, RETURNED, WORD_AFTER, TELLS };

static const char *const tells[TELLS] = {"  callback", "  vectored", "  parameter", "  previous", "  continued", "  framed", "  filtered", "  returned", "  word"};

IMPORT DWORD WINAPI MsgWaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD ms, DWORD mask);

static HWND parent;
static DWORD once;
static char self[260];
static char command[400];

static void tell(DWORD what, DWORD first, DWORD second) {
    SendMessageA(parent, WM_APP + what, first, (LPARAM)second);
}

/* 例外の番号と、旗と引数の数を知らせる。 */
static void tell_record(DWORD what, const ExceptionRecord *record) {
    tell(what, record->code, record->flags << 16 | record->params);
}

static DWORD scenario;

/* 例外の引数の一つ目 (スタックの中の番地) の下の 2 ビットと、例外を上げた所のスタックのすぐ上を指すか、前の記録の
 * 有無も知らせ、7 番からの場合は「続ける」を答える。 */
static LONG WINAPI vectored(Pointers *pointers) {
    const ExceptionRecord *record = pointers->record;
    tell_record(VECTORED, record);
    tell(PARAMETER, record->info[0] & 3u, record->info[0] - pointers->context->esp < 0x1000u);
    tell(PREVIOUS, record->record != NULL, 0);
    return scenario >= 7 ? -1 : 0;
}

static LONG WINAPI continued(Pointers *pointers) {
    tell_record(CONTINUED, pointers->record);
    return 0;
}

static LONG WINAPI filtered(Pointers *pointers) {
    tell_record(FILTERED, pointers->record);
    return 0;
}

static int __cdecl framed(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)frame;
    (void)ctx;
    (void)dispatcher;
    tell_record(FRAMED, record);
    return CONTINUE_SEARCH;
}

/* 文脈の下の 2 ビットを立てて成功する。 */
static DWORD WINAPI odd_context(DWORD *which, LPVOID parameter, LPVOID *context) {
    (void)which;
    (void)parameter;
    tell(CALLBACK_RAN, 0, 0);
    *context = (LPVOID)0x1003u;
    return 1;
}

/* 自分で終えてから、parameter を答える。 */
static DWORD WINAPI completes(DWORD *which, LPVOID parameter, LPVOID *context) {
    tell(CALLBACK_RAN, 0, 0);
    InitOnceComplete(which, 0, (LPVOID)0x2000u);
    *context = NULL;
    return (DWORD)parameter;
}

/* 語を始めていない所へ戻してから、parameter を答える。 */
static DWORD WINAPI resets(DWORD *which, LPVOID parameter, LPVOID *context) {
    tell(CALLBACK_RAN, 0, 0);
    InitOnceInitialize(which);
    *context = NULL;
    return (DWORD)parameter;
}

/* 語を、どのスレッドも初期化してよい印に変えてから成功する。 */
static DWORD WINAPI turns_async(DWORD *which, LPVOID parameter, LPVOID *context) {
    (void)parameter;
    tell(CALLBACK_RAN, 0, 0);
    *which = 3;
    *context = NULL;
    return 1;
}

static void body(void) {
    LPVOID context = NULL;
    BOOL pending;
    BOOL returned;
    if (scenario == 5 || scenario == 8) {
        InitOnceBeginInitialize(&once, 2, &pending, &context);
    }
    SetLastError(0x1234u);
    if (scenario == 6) {
        returned = InitOnceExecuteOnce(&once, turns_async, NULL, &context);
    } else if (scenario == 0) {
        returned = InitOnceExecuteOnce(&once, odd_context, NULL, &context);
    } else if (scenario <= 2) {
        returned = InitOnceExecuteOnce(&once, completes, (LPVOID)(scenario - 1), &context);
    } else if (scenario <= 4) {
        returned = InitOnceExecuteOnce(&once, resets, (LPVOID)(scenario - 3), &context);
    } else {
        returned = InitOnceExecuteOnce(&once, odd_context, NULL, &context);
    }
    tell(RETURNED, (DWORD)returned, GetLastError());
    tell(WORD_AFTER, once, 0);
}

static void child(DWORD which) {
    Registration frame;
    scenario = which;
    AddVectoredExceptionHandler(1, vectored);
    AddVectoredContinueHandler(1, continued);
    SetUnhandledExceptionFilter(filtered);
    attempt(&frame, framed, body);
    ExitProcess(7);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg >= WM_APP && msg < WM_APP + TELLS) {
        put(tells[msg - WM_APP]);
        put("=");
        put_hex(wparam);
        put(" ");
        put_hex((DWORD)lparam);
        put("\r\n");
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void append(DWORD *at, const char *text) {
    for (; *text != 0; text++) {
        command[(*at)++] = *text;
    }
    command[*at] = 0;
}

static void append_hex(DWORD *at, DWORD value) {
    char digits[9] = {0};
    int i;
    for (i = 7; i >= 0; i--) {
        digits[i] = "0123456789abcdef"[value & 0xFu];
        value >>= 4;
    }
    append(at, digits);
}

static DWORD parse_hex(const char *text) {
    DWORD value = 0;
    int i;
    for (i = 0; i < 8; i++) {
        value = (value << 4) | (DWORD)(text[i] <= '9' ? text[i] - '0' : text[i] - 'a' + 10);
    }
    return value;
}

static void run(DWORD which) {
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    char digit[3] = {(char)('0' + which), ' ', 0};
    DWORD at = 0;
    DWORD code = 0;
    DWORD waited;
    MSG message;
    GetModuleFileNameA(NULL, self, sizeof(self));
    append(&at, "\"");
    append(&at, self);
    append(&at, "\" child ");
    append(&at, digit);
    append_hex(&at, (DWORD)parent);
    startup.cb = sizeof(startup);
    line("scenario", which);
    line("  created", (DWORD)CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info));
    do {
        while (PeekMessageA(&message, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&message);
        }
        waited = MsgWaitForMultipleObjects(1, &info.process, FALSE, INFINITE, QS_ALLINPUT);
    } while (waited == 1);
    line("  waited", waited);
    GetExitCodeProcess(info.process, &code);
    line("  exit", code);
    CloseHandle(info.thread);
    CloseHandle(info.process);
}

void entry(void) {
    WNDCLASSA class = {0};
    const char *text = GetCommandLineA();
    DWORD end = length(text);
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetErrorMode(SILENT);
    /* 子のコマンド行の終わりは " child <番号> <hwnd の 8 桁>"。 */
    if (end > 17 && text[end - 17] == ' ' && text[end - 16] == 'c' && text[end - 12] == 'd' && text[end - 11] == ' ') {
        parent = (HWND)parse_hex(text + end - 8);
        child((DWORD)(text[end - 10] - '0'));
    }
    put("oncefatal: start\r\n");
    class.proc = proc;
    class.instance = GetModuleHandleA(NULL);
    class.class_name = "oncefatal";
    RegisterClassA(&class);
    parent = CreateWindowExA(0, "oncefatal", "oncefatal", WS_POPUP, 0, 0, 10, 10, NULL, NULL, class.instance, NULL);
    for (i = 0; i < 9; i++) {
        run(i);
    }
    DestroyWindow(parent);
    put("oncefatal: end\r\n");
    ExitProcess(42);
}
