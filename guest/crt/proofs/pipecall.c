/*
 * guest/crt/pipecall.c の証明 (CBMC。`sake-ci kani` が動かす)。互換層の口がどう答えても、開いた端はちょうど一度閉じ、開けて
 * いない端では往復せず、往復は読み方を変えられた端でだけ行う。
 */
#define SAKE_PROOF 1
#include "../pipecall.c"

_Bool nondet_bool(void);

static int creates;
static int waits;
static int closes;
static int states;
static int trades;
static _Bool opened;
static _Bool moded;
static _Bool traded;

static HANDLE open_answer(void) {
    creates++;
    __CPROVER_assert(!opened, "開けた後は開き直さない");
    opened = nondet_bool();
    return opened ? (HANDLE)8 : INVALID_HANDLE_VALUE;
}

HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD how, DWORD flags, HANDLE model) {
    return open_answer();
}

HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, void *security, DWORD how, DWORD flags, HANDLE model) {
    return open_answer();
}

BOOL WINAPI WaitNamedPipeA(const char *name, DWORD milliseconds) {
    waits++;
    __CPROVER_assert(creates == 1 && !opened, "待つのは最初に開けなかったときだけ");
    return nondet_bool();
}

BOOL WINAPI WaitNamedPipeW(const WCHAR *name, DWORD milliseconds) {
    return WaitNamedPipeA(0, milliseconds);
}

BOOL WINAPI SetNamedPipeHandleState(HANDLE pipe, DWORD *mode, DWORD *collect, DWORD *timeout) {
    states++;
    __CPROVER_assert(opened && pipe == (HANDLE)8 && closes == 0 && *mode == PIPE_READMODE_MESSAGE, "開いた端をメッセージの読み方にする");
    moded = nondet_bool();
    return moded;
}

BOOL WINAPI TransactNamedPipe(HANDLE pipe, void *in, DWORD in_size, void *out, DWORD out_size, DWORD *read, void *overlapped) {
    trades++;
    __CPROVER_assert(moded && pipe == (HANDLE)8 && closes == 0 && overlapped == 0, "読み方を変えた端で往復する");
    traded = nondet_bool();
    return traded;
}

BOOL WINAPI CloseHandle(HANDLE handle) {
    closes++;
    __CPROVER_assert(opened && handle == (HANDLE)8, "開いた端を閉じる");
    return nondet_bool();
}

void WINAPI CrtUnsupported(const char *api, const char *what) {
    __CPROVER_assert(0, "NULL でない名前では止まらない");
}

static void settled(BOOL ok) {
    __CPROVER_assert(creates == (waits ? 2 : 1) && waits <= 1, "開くのは二度まで");
    __CPROVER_assert(closes == (opened ? 1 : 0) && states == (opened ? 1 : 0), "開いた端はちょうど一度閉じる");
    __CPROVER_assert(ok == (opened && moded && traded), "全て済んだときだけ TRUE");
}

/* cbmc::proof unwind(2) */
void call_named_pipe_a_holds(void) {
    static const char name[] = "p";
    DWORD read;
    settled(CallNamedPipeA(name, 0, 0, 0, 0, &read, nondet_bool()));
}

/* cbmc::proof unwind(2) */
void call_named_pipe_w_holds(void) {
    static const WCHAR name[] = {'p', 0};
    DWORD read;
    settled(CallNamedPipeW(name, 0, 0, 0, 0, &read, nondet_bool()));
}
