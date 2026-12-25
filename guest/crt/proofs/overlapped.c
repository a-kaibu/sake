/*
 * guest/crt/overlapped.c の関数の証明 (CBMC。`sake-ci kani` が動かす)。ビルドする
 * DLL と同じ本体を取り込み、kernel32 の関数だけをここで置く。待つ関数は、待つ間に他のスレッドが読み書きを終えることを代わりにする。
 */
#define SAKE_PROOF 1
#include "../overlapped.c"

DWORD nondet_dword(void);
BOOL nondet_bool(void);

static DWORD error_word;
static OVERLAPPED given;
static HANDLE waited_for;
static DWORD waited_millis;
static DWORD waits;
static DWORD outcome;
static BOOL stopped;

void WINAPI SetLastError(DWORD code) {
    error_word = code;
}

void WINAPI CrtUnsupported(const char *api, const char *what) {
    (void)api;
    (void)what;
    stopped = TRUE;
}

DWORD WINAPI WaitForSingleObjectEx(HANDLE handle, DWORD milliseconds, BOOL alertable) {
    (void)alertable;
    waits++;
    waited_for = handle;
    waited_millis = milliseconds;
    outcome = nondet_dword();
    if (outcome == WAIT_OBJECT_0) {
        given.internal = nondet_dword();
        given.internal_high = nondet_dword();
    }
    if (outcome == WAIT_FAILED) {
        error_word = nondet_dword();
    }
    return outcome;
}

/* 範囲: GetOverlappedResult と GetOverlappedResultEx (CBMC)。OVERLAPPED の全ての欄・ハンドル・時間と、待ちの全ての答えと待つ間に変わる欄。並行に動く他のスレッドを除く。 */
/* cbmc::proof unwind(14) */
void overlapped_result(void) {
    HANDLE file = (HANDLE)nondet_dword();
    DWORD before = nondet_dword();
    DWORD milliseconds = nondet_dword();
    DWORD count = before;
    BOOL plain = nondet_bool();
    DWORD first;
    BOOL answer;
    given.internal = nondet_dword();
    given.internal_high = nondet_dword();
    given.event = (HANDLE)nondet_dword();
    first = given.internal;
    if (plain) {
        BOOL wait = nondet_bool();
        milliseconds = wait ? INFINITE : 0;
        answer = GetOverlappedResult(file, &given, &count, wait);
    } else {
        answer = GetOverlappedResultEx(file, &given, &count, milliseconds, nondet_bool());
    }
    __CPROVER_assert(waits == (first == STATUS_PENDING && milliseconds != 0 ? 1u : 0u), "済んでいれば待たず、待つのは一度だけ");
    __CPROVER_assert(!waits || (waited_for == (given.event ? given.event : file) && waited_millis == milliseconds), "イベントがあればイベントを、無ければファイルを待つ");
    if (first == STATUS_PENDING && (!waits || outcome != WAIT_OBJECT_0)) {
        __CPROVER_assert(!answer && count == before && !stopped, "済んでいなければ FALSE で、転送量を書かない");
        __CPROVER_assert(waits || error_word == ERROR_IO_INCOMPLETE, "待たないなら ERROR_IO_INCOMPLETE");
        __CPROVER_assert(!waits || outcome == WAIT_FAILED || error_word == outcome, "時間切れは待ちの答えを最後のエラーにする");
        return;
    }
    __CPROVER_assert(count == given.internal_high, "転送量を書く");
    __CPROVER_assert(answer == (given.internal >> 31 == 0), "成功の番号なら TRUE");
    __CPROVER_assert(stopped || (given.internal == 0) == (error_word == 0), "成功だけが最後のエラーを 0 にする");
    __CPROVER_assert(given.internal != 0xC0000011u || error_word == 38u, "ファイルの終わりは ERROR_HANDLE_EOF");
}
