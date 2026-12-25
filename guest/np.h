/*
 * 名前付きのパイプの縦断シナリオの共通部分: 宣言、答えを書く関数、別のスレッドで動かす呼び出し。
 *
 * どの呼び出しも戻らないことがあるので、全て別のスレッドで動かし、150 ミリ秒の間に戻らなければ「waits」と書いて先へ進む。
 * 後で戻るはずの所で `later` が答えを書く。
 */
#ifndef SAKE_GUEST_NP_H
#define SAKE_GUEST_NP_H

#include "out.h"

typedef struct {
    DWORD internal;
    DWORD internal_high;
    DWORD offset;
    DWORD offset_high;
    HANDLE event;
} OVERLAPPED;

IMPORT HANDLE WINAPI CreateNamedPipeA(LPCSTR name, DWORD open, DWORD mode, DWORD instances, DWORD out_size, DWORD in_size, DWORD timeout,
                                      LPVOID security);
IMPORT HANDLE WINAPI CreateNamedPipeW(const unsigned short *name, DWORD open, DWORD mode, DWORD instances, DWORD out_size, DWORD in_size,
                                      DWORD timeout, LPVOID security);
IMPORT BOOL WINAPI WaitNamedPipeA(LPCSTR name, DWORD milliseconds);
IMPORT BOOL WINAPI WaitNamedPipeW(const unsigned short *name, DWORD milliseconds);
IMPORT BOOL WINAPI ConnectNamedPipe(HANDLE pipe, OVERLAPPED *overlapped);
IMPORT BOOL WINAPI DisconnectNamedPipe(HANDLE pipe);
IMPORT BOOL WINAPI TransactNamedPipe(HANDLE pipe, void *in, DWORD in_size, void *out, DWORD out_size, DWORD *read, OVERLAPPED *overlapped);
IMPORT BOOL WINAPI SetNamedPipeHandleState(HANDLE pipe, DWORD *mode, DWORD *collect, DWORD *timeout);
IMPORT BOOL WINAPI GetNamedPipeHandleStateA(HANDLE pipe, DWORD *state, DWORD *instances, DWORD *collect, DWORD *timeout, char *user, DWORD size);
IMPORT BOOL WINAPI GetNamedPipeHandleStateW(HANDLE pipe, DWORD *state, DWORD *instances, DWORD *collect, DWORD *timeout, unsigned short *user,
                                           DWORD size);
IMPORT BOOL WINAPI GetNamedPipeInfo(HANDLE pipe, DWORD *flags, DWORD *out_size, DWORD *in_size, DWORD *instances);
IMPORT BOOL WINAPI PeekNamedPipe(HANDLE pipe, void *buffer, DWORD size, DWORD *read, DWORD *available, DWORD *left);
IMPORT BOOL WINAPI FlushFileBuffers(HANDLE file);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 0x1234u
#define DUPLEX 3u
#define FIRST 0x80000u
#define ASYNC 0x40000000u
/* パイプの作り (メッセージ) と、読み方 (メッセージ) と、待たない設定。 */
#define MESSAGE 4u
#define READ_MESSAGE 2u
#define NOWAIT 1u
#define READ_WRITE (GENERIC_READ | GENERIC_WRITE)

#ifdef NP_CALLS
IMPORT BOOL WINAPI CallNamedPipeA(LPCSTR name, void *in, DWORD in_size, void *out, DWORD out_size, DWORD *read, DWORD timeout);
IMPORT BOOL WINAPI CallNamedPipeW(const unsigned short *name, void *in, DWORD in_size, void *out, DWORD out_size, DWORD *read,
                                  DWORD timeout);
#endif

typedef enum { CONNECT, READ, WRITE, PEEK, FLUSH, DISCONNECT, TRANSACT, WAIT, CALL } Kind;

typedef struct {
    Kind kind;
    HANDLE pipe;
    LPCSTR name;
    const unsigned short *wide;
    DWORD timeout;
    const char *send;
    DWORD send_len;
    DWORD len;
    /* 答え。 */
    BOOL ok;
    DWORD error;
    DWORD count;
    DWORD available;
    DWORD left;
    char data[256];
    HANDLE thread;
    const char *label;
} Job;

/* 待ったままの呼び出しと、いま動かす呼び出し。 */
static Job jobs[12];

static inline void put_dec(DWORD value) {
    char digits[11];
    int at = 10;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10u);
        value /= 10u;
    } while (value != 0);
    put(&digits[at]);
}

static inline void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    if (value == 0x5555u) {
        put("kept");
    } else {
        put_dec(value);
    }
}

static inline void say(const char *name, BOOL ok, DWORD error) {
    put(name);
    put(":");
    field("ok", (DWORD)ok);
    if (error == MARK) {
        put(" error=kept");
    } else {
        field("error", error);
    }
}

static inline void end(void) {
    put("\r\n");
}

static inline DWORD WINAPI run_job(LPVOID parameter) {
    Job *job = parameter;
    DWORD i;
    for (i = 0; i < sizeof job->data; i++) {
        job->data[i] = '.';
    }
    job->count = job->available = job->left = 0x5555u;
    SetLastError(MARK);
    switch (job->kind) {
    case CONNECT:
        job->ok = ConnectNamedPipe(job->pipe, NULL);
        break;
    case READ:
        job->ok = ReadFile(job->pipe, job->data, job->len, &job->count, NULL);
        break;
    case WRITE:
        job->ok = WriteFile(job->pipe, job->send, job->send_len, &job->count, NULL);
        break;
    case PEEK:
        job->ok = PeekNamedPipe(job->pipe, job->data, job->len, &job->count, &job->available, &job->left);
        break;
    case FLUSH:
        job->ok = FlushFileBuffers(job->pipe);
        break;
    case DISCONNECT:
        job->ok = DisconnectNamedPipe(job->pipe);
        break;
    case TRANSACT:
        job->ok = TransactNamedPipe(job->pipe, (void *)job->send, job->send_len, job->data, job->len, &job->count, NULL);
        break;
#ifdef NP_WAITS
    case WAIT:
        job->ok = WaitNamedPipeA(job->name, job->len);
        break;
#endif
#ifdef NP_CALLS
    case CALL:
        job->ok = job->wide ? CallNamedPipeW(job->wide, (void *)job->send, job->send_len, job->data, job->len, &job->count, job->timeout)
                            : CallNamedPipeA(job->name, (void *)job->send, job->send_len, job->data, job->len, &job->count, job->timeout);
        break;
#endif
    default:
        break;
    }
    job->error = GetLastError();
    return 0;
}

static inline void answer(Job *job) {
    DWORD i;
    char one[2];
    CloseHandle(job->thread);
    job->thread = NULL;
    say(job->label, job->ok, job->error);
    if (job->kind == READ || job->kind == WRITE || job->kind == PEEK || job->kind == TRANSACT || job->kind == CALL) {
        field("count", job->count);
    }
    if (job->kind == PEEK) {
        field("available", job->available);
        if (job->left > 0x7FFFFFFFu) {
            put(" left=-");
            put_dec(0u - job->left);
        } else {
            field("left", job->left);
        }
    }
    if (job->kind == READ || job->kind == PEEK || job->kind == TRANSACT || job->kind == CALL) {
        put(" [");
        one[1] = 0;
        for (i = 0; i < job->len && i < 12u; i++) {
            one[0] = job->data[i];
            put(one);
        }
        put("]");
    }
    end();
}

/* 答えが出ていれば書き、出ていなければ待っていると書く。 */
static inline BOOL later(Job *job, const char *label) {
    job->label = label;
    if (job->thread == NULL) {
        put(label);
        put(": already answered\r\n");
        return FALSE;
    }
    if (WaitForSingleObject(job->thread, 150) != WAIT_OBJECT_0) {
        put(label);
        put(": waits\r\n");
        return FALSE;
    }
    answer(job);
    return TRUE;
}

static inline BOOL start(Job *job, const char *label) {
    job->thread = CreateThread(NULL, 0, run_job, job, 0, NULL);
    return later(job, label);
}

static inline Job *fresh(Kind kind, HANDLE pipe) {
    DWORD i;
    for (i = 0; i < 12u; i++) {
        if (jobs[i].thread == NULL) {
            jobs[i].kind = kind;
            jobs[i].pipe = pipe;
            return &jobs[i];
        }
    }
    put("no free job\r\n");
    ExitProcess(3);
}

static inline Job *act(const char *label, Kind kind, HANDLE pipe) {
    Job *job = fresh(kind, pipe);
    start(job, label);
    return job;
}

static inline Job *rd(const char *label, HANDLE pipe, DWORD len) {
    Job *job = fresh(READ, pipe);
    job->len = len;
    start(job, label);
    return job;
}

static inline Job *pk(const char *label, HANDLE pipe, DWORD len) {
    Job *job = fresh(PEEK, pipe);
    job->len = len;
    start(job, label);
    return job;
}

static inline Job *wrn(const char *label, HANDLE pipe, const char *text, DWORD len) {
    Job *job = fresh(WRITE, pipe);
    job->send = text;
    job->send_len = len;
    start(job, label);
    return job;
}

static inline Job *wr(const char *label, HANDLE pipe, const char *text) {
    return wrn(label, pipe, text, length(text));
}

static inline DWORD WINAPI run_close(LPVOID pipe) {
    return (DWORD)CloseHandle(pipe);
}

/* 端を閉じる。同じ端の呼び出しが待っていれば、閉じる方も待つことがある。 */
static inline void shut(HANDLE pipe) {
    HANDLE thread = CreateThread(NULL, 0, run_close, pipe, 0, NULL);
    if (WaitForSingleObject(thread, 150) != WAIT_OBJECT_0) {
        put("close: waits\r\n");
    }
    CloseHandle(thread);
}

static inline HANDLE server(const char *name, DWORD open, DWORD mode, DWORD instances, DWORD room) {
    HANDLE pipe;
    SetLastError(MARK);
    pipe = CreateNamedPipeA(name, open, mode, instances, room, room, 0, NULL);
    if (pipe == INVALID_HANDLE_VALUE) {
        say("server failed", FALSE, GetLastError());
        end();
    }
    return pipe;
}

static inline HANDLE client(const char *name, DWORD access, DWORD flags) {
    HANDLE pipe;
    SetLastError(MARK);
    pipe = CreateFileA(name, access, 0, NULL, OPEN_EXISTING, flags, NULL);
    if (pipe == INVALID_HANDLE_VALUE) {
        say("client failed", FALSE, GetLastError());
        end();
    }
    return pipe;
}

static inline Job *trade(const char *label, HANDLE pipe, const char *text, DWORD len) {
    Job *job = fresh(TRANSACT, pipe);
    job->send = text;
    job->send_len = length(text);
    job->len = len;
    start(job, label);
    return job;
}

static inline void mode(const char *label, HANDLE pipe, DWORD value) {
    BOOL ok;
    SetLastError(MARK);
    ok = SetNamedPipeHandleState(pipe, &value, NULL, NULL);
    say(label, ok, GetLastError());
    end();
}

/* 端の読み方・置ける量・数。 */
static inline void state(const char *label, HANDLE pipe) {
    DWORD flags = 0x5555u;
    DWORD out_size = 0x5555u;
    DWORD in_size = 0x5555u;
    DWORD most = 0x5555u;
    DWORD now = 0x5555u;
    DWORD instances = 0x5555u;
    BOOL ok;
    SetLastError(MARK);
    ok = GetNamedPipeInfo(pipe, &flags, &out_size, &in_size, &most);
    say(label, ok, GetLastError());
    field("flags", flags);
    field("out", out_size);
    field("in", in_size);
    field("most", most);
    end();
    SetLastError(MARK);
    ok = GetNamedPipeHandleStateA(pipe, &now, &instances, NULL, NULL, NULL, 0);
    say("  state", ok, GetLastError());
    field("mode", now);
    field("instances", instances);
    end();
}

#ifdef NP_CALLS
static inline Job *called(const char *label, LPCSTR name, const unsigned short *wide, const char *text, DWORD len, DWORD timeout) {
    Job *job = fresh(CALL, NULL);
    job->name = name;
    job->wide = wide;
    job->send = text;
    job->send_len = length(text);
    job->len = len;
    job->timeout = timeout;
    start(job, label);
    return job;
}
#endif

#endif
