/*
 * 名前付きのパイプの、開いて・送って・受けて・閉じる一まとめの往復 (CallNamedPipe)。
 */
#define NP_CALLS
#include "np.h"

#define N "\\\\.\\pipe\\sake.call"

static void calls(void) {
    HANDLE one;
    HANDLE two;
    Job *job;
    Job *serve;
    put("== calls\r\n");
    call("call missing", N, "abc", 8, 10);
    call("call file", "sake.pipe", "abc", 8, 10);
    one = server(N, DUPLEX, MESSAGE | READ_MESSAGE, 1, 64);
    serve = act("call.connect", CONNECT, one);
    job = call("call", N, "question", 12, 0xFFFFFFFFu);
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
    call("call disconnected", N, "abc", 8, 1);
    serve = act("call.connect", CONNECT, one);
    job = call("call short", N, "question", 3, 0);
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
    call("call busy", N, "abc", 8, 1);
    shut(two);
    shut(one);
    one = server(N, DUPLEX, 0, 1, 64);
    call("call bytes", N, "abc", 8, 10);
    act("call bytes.connect", CONNECT, one);
    shut(one);
    one = server(N, 1, MESSAGE | READ_MESSAGE, 1, 64);
    call("call one way", N, "abc", 8, 10);
    shut(one);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    calls();
    ExitProcess(42);
}
