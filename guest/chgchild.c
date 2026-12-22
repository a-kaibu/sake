/*
 * 別のプロセスの起こしたディレクトリの変化の通知 (kernel32 の FindFirstChangeNotificationA)。同じ実行ファイルを引数 "child"
 * で子として起こす。通知は、変化を起こしたのがどのプロセスでも合図される。
 *
 * 親の行:
 * - first: 見張るディレクトリの通知。
 * - quiet: 子が何もしていない間の待ち。
 * - child.create: 子がファイルを作った後の待ち。
 * - child.exit: 子の終了コード。子は、親のファイルの作成の前と後の自分の通知の待ちの答え (0 か 0x102) を 0x1000 倍と
 *   等倍で足して返す。
 * - after.quiet・after.create: 子が通知を閉じずに終わった後の、次の要求の待ちと、親のファイルの作成の後の待ち。
 */
#include "out.h"

typedef struct {
    DWORD cb;
    DWORD unused[16];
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
IMPORT HANDLE WINAPI FindFirstChangeNotificationA(LPCSTR path, BOOL subtree, DWORD filter);
IMPORT BOOL WINAPI FindNextChangeNotification(HANDLE handle);
IMPORT BOOL WINAPI FindCloseChangeNotification(HANDLE handle);

#define MARK 1234u
#define EVENT_ALL_ACCESS 0x1F0003u
#define DIR "sake_chgchild"
#define READY "sake.chgchild.ready"
#define GO "sake.chgchild.go"
#define FILE_NAME_CHANGE 0x1u
#define SOON 5000
#define QUIET 200

static char self[260];
static char command[300];

static void answer(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void wait(const char *name, HANDLE handle, DWORD time) {
    SetLastError(MARK);
    answer(name, WaitForSingleObject(handle, time));
}

static void make(LPCSTR path) {
    CloseHandle(CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL));
}

static void child(void) {
    HANDLE ready = OpenEventA(EVENT_ALL_ACCESS, FALSE, READY);
    HANDLE go = OpenEventA(EVENT_ALL_ACCESS, FALSE, GO);
    HANDLE own;
    DWORD before;
    DWORD after;
    make(DIR "\\by_child");
    own = FindFirstChangeNotificationA(DIR, FALSE, FILE_NAME_CHANGE);
    before = WaitForSingleObject(own, QUIET);
    SetEvent(ready);
    WaitForSingleObject(go, 10000);
    after = WaitForSingleObject(own, SOON);
    /* 自分の通知を閉じずに終わる。 */
    ExitProcess(before * 0x1000u + after);
}

/* コマンドラインの最後が " child" か。 */
static BOOL is_child(const char *line) {
    const char *word = " child";
    DWORD end = length(line);
    DWORD i;
    if (end < 6) {
        return FALSE;
    }
    for (i = 0; i < 6; i++) {
        if (line[end - 6 + i] != word[i]) {
            return FALSE;
        }
    }
    return TRUE;
}

static void append(DWORD *at, const char *text) {
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        command[(*at)++] = text[i];
    }
    command[*at] = 0;
}

void entry(void) {
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    HANDLE ready;
    HANDLE go;
    HANDLE names;
    DWORD at = 0;
    DWORD code = 0;
    if (is_child(GetCommandLineA())) {
        child();
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA(DIR, NULL);
    ready = CreateEventA(NULL, TRUE, FALSE, READY);
    go = CreateEventA(NULL, TRUE, FALSE, GO);
    SetLastError(MARK);
    names = FindFirstChangeNotificationA(DIR, FALSE, FILE_NAME_CHANGE);
    answer("first", names != INVALID_HANDLE_VALUE);
    wait("quiet", names, QUIET);

    GetModuleFileNameA(NULL, self, sizeof self);
    append(&at, "\"");
    append(&at, self);
    append(&at, "\" child");
    startup.cb = sizeof startup;
    line("create", (DWORD)CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info));
    line("ready", WaitForSingleObject(ready, 10000));
    wait("child.create", names, SOON);
    FindNextChangeNotification(names);

    make(DIR "\\by_parent");
    SetEvent(go);
    wait("parent.create", names, SOON);
    line("exit", WaitForSingleObject(info.process, 20000));
    GetExitCodeProcess(info.process, &code);
    line("child.exit", code);

    FindNextChangeNotification(names);
    wait("after.quiet", names, QUIET);
    make(DIR "\\after");
    wait("after.create", names, SOON);
    line("close", (DWORD)FindCloseChangeNotification(names));

    DeleteFileA(DIR "\\by_child");
    DeleteFileA(DIR "\\by_parent");
    DeleteFileA(DIR "\\after");
    RemoveDirectoryA(DIR);
    CloseHandle(info.process);
    CloseHandle(info.thread);
    put("chgchild: end\r\n");
    ExitProcess(42);
}
