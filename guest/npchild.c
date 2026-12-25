/*
 * 別のプロセスとつなぐ名前付きのパイプ。同じ実行ファイルを引数を付けて子として起こす。
 *
 * - 子が開いて書き、親が読んで返す。どちらの向きでも、待っている読み・つなぐ待ち・空きを待つことが、相手のプロセスの出来事で解ける。
 * - 子が端を閉じずに終わると、親の待っている読みが解ける。
 * - 子の作ったパイプへ、親がつなぐ。子の終わりで、親の端も切れる。
 */
#include "np.h"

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

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security, BOOL inherit, DWORD flags,
                                  LPVOID environment, LPCSTR directory, STARTUPINFOA *startup, PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT HANDLE WINAPI CreateIoCompletionPort(HANDLE file, HANDLE port, DWORD key, DWORD threads);
IMPORT BOOL WINAPI GetQueuedCompletionStatus(HANDLE port, DWORD *count, DWORD *key, OVERLAPPED **overlapped, DWORD milliseconds);

#define N "\\\\.\\pipe\\sake.parent"
#define C "\\\\.\\pipe\\sake.child"

static char self[260];
static char command[300];

static HANDLE launch(const char *argument) {
    STARTUPINFOA startup;
    PROCESS_INFORMATION made;
    DWORD i;
    DWORD at = 0;
    for (i = 0; i < sizeof startup; i++) {
        ((char *)&startup)[i] = 0;
    }
    startup.cb = sizeof startup;
    command[at++] = '"';
    for (i = 0; self[i] != 0; i++) {
        command[at++] = self[i];
    }
    command[at++] = '"';
    command[at++] = ' ';
    for (i = 0; argument[i] != 0; i++) {
        command[at++] = argument[i];
    }
    command[at] = 0;
    if (!CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &made)) {
        put("CreateProcess failed\r\n");
        ExitProcess(4);
    }
    CloseHandle(made.thread);
    return made.process;
}

static void exited(const char *label, HANDLE process) {
    DWORD code = 0;
    WaitForSingleObject(process, INFINITE);
    GetExitCodeProcess(process, &code);
    put(label);
    field("code", code);
    end();
    CloseHandle(process);
}

/* 待っている呼び出しの済むのを、時間を決めずに待つ。 */
static void done(Job *job, const char *label) {
    if (job->thread != NULL) {
        WaitForSingleObject(job->thread, INFINITE);
        later(job, label);
    }
}

/* 子: 親のパイプへつなぎ、書いて、返事を読み、閉じずに終わる。 */
static DWORD child_client(void) {
    HANDLE pipe;
    char data[8];
    DWORD count = 0;
    DWORD i;
    DWORD sum = 0;
    if (!WaitNamedPipeA(N, 0xFFFFFFFFu)) {
        return 100;
    }
    pipe = CreateFileA(N, READ_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
    if (pipe == INVALID_HANDLE_VALUE) {
        return 101;
    }
    if (!WriteFile(pipe, "hello", 5, &count, NULL) || count != 5) {
        return 102;
    }
    if (!ReadFile(pipe, data, sizeof data, &count, NULL)) {
        return 103;
    }
    for (i = 0; i < count; i++) {
        sum += (DWORD)(data[i] - '0');
    }
    /* 親が次の読みを始めてから終わる。 */
    Sleep(300);
    return sum;
}

/* 子: 自分のパイプを作って待ち、読んだものを返し、読まれてから終わる。 */
static DWORD child_server(void) {
    HANDLE pipe = CreateNamedPipeA(C, DUPLEX, 0, 1, 64, 64, 0, NULL);
    char data[8];
    DWORD count = 0;
    if (pipe == INVALID_HANDLE_VALUE) {
        return 110;
    }
    if (!ConnectNamedPipe(pipe, NULL) && GetLastError() != 535) {
        return 111;
    }
    if (!ReadFile(pipe, data, sizeof data, &count, NULL)) {
        return 112;
    }
    if (!WriteFile(pipe, data, count, &count, NULL) || !FlushFileBuffers(pipe)) {
        return 113;
    }
    return count;
}

static HANDLE reach(const char *name) {
    HANDLE pipe;
    while ((pipe = CreateFileA(name, READ_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL)) == INVALID_HANDLE_VALUE) {
        Sleep(20);
    }
    return pipe;
}

static void parent_serves(void) {
    HANDLE one = server(N, DUPLEX, 0, 1, 64);
    HANDLE keep = client(N, READ_WRITE, 0);
    HANDLE child = launch("client");
    Job *job;
    act("serve.connected", CONNECT, one);
    Sleep(300);
    act("serve.disconnect", DISCONNECT, one);
    shut(keep);
    /* 子は空きを待っている。つなぐのを待ち始めると、子がつながる。 */
    job = fresh(CONNECT, one);
    job->label = "serve.connect";
    job->thread = CreateThread(NULL, 0, run_job, job, 0, NULL);
    done(job, "serve.connect");
    job = fresh(READ, one);
    job->len = 8;
    job->thread = CreateThread(NULL, 0, run_job, job, 0, NULL);
    done(job, "serve.read");
    wr("serve.write", one, "123");
    job = fresh(READ, one);
    job->len = 8;
    job->thread = CreateThread(NULL, 0, run_job, job, 0, NULL);
    done(job, "serve.read after exit");
    exited("serve.child", child);
    state("serve.state", one);
    wr("serve.write after exit", one, "4");
    shut(one);
}

/* 非同期の端と完了ポート。相手は子。 */
static void parent_ports(void) {
    static OVERLAPPED over;
    static char data[8];
    HANDLE one = server(N, DUPLEX | ASYNC, 0, 1, 64);
    HANDLE port = CreateIoCompletionPort(one, NULL, 5, 1);
    HANDLE child;
    OVERLAPPED *got;
    DWORD count;
    DWORD key;
    DWORD step;
    BOOL ok;
    ConnectNamedPipe(one, &over);
    child = launch("client");
    for (step = 0; step < 4u; step++) {
        count = key = 0x5555u;
        got = NULL;
        SetLastError(MARK);
        ok = GetQueuedCompletionStatus(port, &count, &key, &got, INFINITE);
        say("port.packet", ok, GetLastError());
        field("count", count);
        field("key", key);
        field("mine", got == &over);
        end();
        if (step == 1) {
            WriteFile(one, "45", 2, NULL, &over);
        } else if (step != 3) {
            ReadFile(one, data, sizeof data, NULL, &over);
        }
    }
    exited("port.child", child);
    CloseHandle(one);
    CloseHandle(port);
}

static void parent_calls(void) {
    HANDLE child = launch("server");
    HANDLE pipe = reach(C);
    Job *job;
    wr("call.write", pipe, "abcd");
    job = fresh(READ, pipe);
    job->len = 8;
    job->thread = CreateThread(NULL, 0, run_job, job, 0, NULL);
    done(job, "call.read");
    exited("call.child", child);
    rd("call.read after exit", pipe, 8);
    state("call.state", pipe);
    shut(pipe);
    pipe = CreateFileA(C, READ_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
    say("call.open after exit", pipe != INVALID_HANDLE_VALUE, GetLastError());
    end();
}

void entry(void) {
    const char *line = GetCommandLineA();
    DWORD at = length(line);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetModuleFileNameA(NULL, self, sizeof self);
    if (at > 6 && line[at - 1] == 't' && line[at - 2] == 'n' && line[at - 3] == 'e') {
        ExitProcess(child_client());
    }
    if (at > 6 && line[at - 1] == 'r' && line[at - 2] == 'e' && line[at - 3] == 'v') {
        ExitProcess(child_server());
    }
    parent_serves();
    parent_ports();
    parent_calls();
    ExitProcess(42);
}
