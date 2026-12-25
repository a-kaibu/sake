/*
 * 名前付きのパイプの、開いて・送って・受けて・閉じる一まとめの往復 (CallNamedPipe)。
 */
#define NP_CALLS
#include "np.h"

#define N "\\\\.\\pipe\\sake.call"

static const unsigned short wide[] = {'\\', '\\', '.', '\\', 'p', 'i', 'p', 'e', '\\', 's', 'a', 'k', 'e', '.', 'c', 'a', 'l', 'l', 0};

static void calls(void) {
    HANDLE one;
    HANDLE two;
    Job *job;
    Job *serve;
    put("== calls\r\n");
    called("call missing", N, NULL, "abc", 8, 10);
    called("call file", "sake.pipe", NULL, "abc", 8, 10);
    one = server(N, DUPLEX, MESSAGE | READ_MESSAGE, 1, 64);
    serve = act("call.connect", CONNECT, one);
    job = called("call", N, NULL, "question", 12, 0xFFFFFFFFu);
    if (serve->thread != NULL) {
        later(serve, "call.connected");
    }
    rd("call.server read", one, 12);
    wr("call.server write", one, "answer");
    if (job->thread != NULL) {
        later(job, "call.done");
    }
    rd("call.server end", one, 8);
    act("call.disconnect", DISCONNECT, one);
    called("call disconnected", N, NULL, "abc", 8, 1);
    serve = act("call.connect", CONNECT, one);
    job = called("call short", N, NULL, "question", 3, 0);
    if (serve->thread != NULL) {
        later(serve, "call short.connected");
    }
    rd("call short.server read", one, 12);
    wr("call short.server write", one, "answer");
    if (job->thread != NULL) {
        later(job, "call short.done");
    }
    act("call.disconnect", DISCONNECT, one);
    serve = act("call.connect", CONNECT, one);
    two = client(N, READ_WRITE, 0);
    later(serve, "call busy.connected");
    called("call busy", N, NULL, "abc", 8, 1);
    shut(two);
    shut(one);
    one = server(N, DUPLEX, 0, 1, 64);
    called("call bytes", N, NULL, "abc", 8, 10);
    act("call bytes.connect", CONNECT, one);
    shut(one);
    one = server(N, 1, MESSAGE | READ_MESSAGE, 1, 64);
    called("call one way", N, NULL, "abc", 8, 10);
    shut(one);
    /* 使われている間に始めた往復は、サーバーが次の相手を待つと進む。 */
    one = server(N, DUPLEX, MESSAGE | READ_MESSAGE, 1, 64);
    two = client(N, READ_WRITE, 0);
    job = called("call later", N, NULL, "question", 12, 0xFFFFFFFFu);
    shut(two);
    act("call later.disconnect", DISCONNECT, one);
    serve = act("call later.connect", CONNECT, one);
    if (serve->thread != NULL) {
        later(serve, "call later.connected");
    }
    rd("call later.server read", one, 12);
    wr("call later.server write", one, "answer");
    if (job->thread != NULL) {
        later(job, "call later.done");
    }
    shut(one);
    /* W 版。 */
    called("wide missing", NULL, wide, "abc", 8, 10);
    one = server(N, DUPLEX, MESSAGE | READ_MESSAGE, 1, 64);
    serve = act("wide.connect", CONNECT, one);
    job = called("wide", NULL, wide, "question", 12, 0);
    if (serve->thread != NULL) {
        later(serve, "wide.connected");
    }
    rd("wide.server read", one, 12);
    wr("wide.server write", one, "answer");
    if (job->thread != NULL) {
        later(job, "wide.done");
    }
    shut(one);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    calls();
    ExitProcess(42);
}
