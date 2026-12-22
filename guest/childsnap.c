/*
 * 子のプロセスのいるときのプロセスの一覧の写し (kernel32 の CreateToolhelp32Snapshot・Process32First・Process32Next)。
 * 同じ実行ファイルを引数 "child <自分のプロセス ID>" で子として起こし、子が名前付きのイベントを待つ間と、子が終わってハンドルを
 * まだ閉じていない間と、閉じた後に写しを作り、子の項目が一つあるか、親の番号が自分か、スレッドの数、実行ファイルの名前が自分と
 * 同じかを書く。子は自分の写しの中の自分と親の項目を調べ、成り立つものの印の和を終了コードで返す (1 自分がある、2 自分の親が
 * 渡された番号、4 自分のスレッドは 1 つ、8 親がある、16 親の名前が自分と同じ、32 どちらも一つずつ)。番号は実行ごとに違うので、比べた結果だけを書く。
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

typedef struct {
    DWORD size;
    DWORD usage;
    DWORD process;
    DWORD heap;
    DWORD module;
    DWORD threads;
    DWORD parent;
    LONG priority;
    DWORD flags;
    char name[260];
} PROCESSENTRY32;

typedef struct {
    DWORD count;
    DWORD parent;
    DWORD threads;
    BOOL named;
} Found;

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT HANDLE WINAPI OpenEventA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI CreateToolhelp32Snapshot(DWORD flags, DWORD process);
IMPORT BOOL WINAPI Process32First(HANDLE snapshot, PROCESSENTRY32 *entry);
IMPORT BOOL WINAPI Process32Next(HANDLE snapshot, PROCESSENTRY32 *entry);

#define EVENT_ALL_ACCESS 0x1F0003u
#define GO "sake.childsnap.go"
#define READY "sake.childsnap.ready"

static char self[260];
static char command[400];
static PROCESSENTRY32 entry_seen;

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

/* 写しの中の、番号 `process` の項目。 */
static Found find(DWORD process) {
    Found found = {0, 0, 0, FALSE};
    HANDLE snapshot = CreateToolhelp32Snapshot(2, 0);
    BOOL more;
    DWORD start = 0;
    DWORD i;
    for (i = 0; self[i] != 0; i++) {
        if (self[i] == '\\') {
            start = i + 1;
        }
    }
    entry_seen.size = sizeof entry_seen;
    for (more = Process32First(snapshot, &entry_seen); more; more = Process32Next(snapshot, &entry_seen)) {
        if (entry_seen.process == process) {
            found.count++;
            found.parent = entry_seen.parent;
            found.threads = entry_seen.threads;
            for (i = 0; entry_seen.name[i] != 0 && entry_seen.name[i] == self[start + i]; i++) {
            }
            found.named = entry_seen.name[i] == self[start + i];
        }
    }
    CloseHandle(snapshot);
    return found;
}

static void child(const char *argument) {
    DWORD parent = parse_hex(argument);
    HANDLE go = OpenEventA(EVENT_ALL_ACCESS, FALSE, GO);
    HANDLE ready = OpenEventA(EVENT_ALL_ACCESS, FALSE, READY);
    Found own = find(GetCurrentProcessId());
    Found above = find(parent);
    DWORD code = 0;
    code |= own.count != 0 ? 1u : 0u;
    code |= own.parent == parent ? 2u : 0u;
    code |= own.threads == 1 ? 4u : 0u;
    code |= above.count != 0 ? 8u : 0u;
    code |= above.named ? 16u : 0u;
    code |= own.count == 1 && above.count == 1 ? 32u : 0u;
    SetEvent(ready);
    WaitForSingleObject(go, 10000);
    ExitProcess(code);
}

static void show(const char *name, DWORD process) {
    Found found = find(process);
    put(name);
    put(" count=");
    put_hex(found.count);
    put(" mine=");
    put_hex(found.parent == GetCurrentProcessId());
    put(" threads=");
    put_hex(found.threads);
    put(" named=");
    put_hex((DWORD)found.named);
    put("\r\n");
}

void entry(void) {
    HANDLE go;
    HANDLE ready;
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    DWORD at = 0;
    DWORD code = 0;
    const char *argument = child_argument(GetCommandLineA());
    GetModuleFileNameA(NULL, self, sizeof self);
    if (argument != NULL) {
        child(argument);
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childsnap: start\r\n");
    go = CreateEventA(NULL, TRUE, FALSE, GO);
    ready = CreateEventA(NULL, TRUE, FALSE, READY);
    append(command, &at, "\"");
    append(command, &at, self);
    append(command, &at, "\" child ");
    append_hex(command, &at, GetCurrentProcessId());
    startup.cb = sizeof startup;
    line("create", (DWORD)CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info));
    line("ready", WaitForSingleObject(ready, 10000));
    show("running", info.process_id);
    SetEvent(go);
    line("wait", WaitForSingleObject(info.process, 10000));
    GetExitCodeProcess(info.process, &code);
    line("child", code);
    show("ended", info.process_id);
    CloseHandle(info.thread);
    CloseHandle(info.process);
    show("closed", info.process_id);
    put("childsnap: end\r\n");
    ExitProcess(42);
}
