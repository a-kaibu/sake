/*
 * guest/crt/msvcrt の startup.c と lowio.c の証明 (CBMC)。ビルドする DLL と同じ関数を取り込み、錠と確保だけをここで置く。
 */
#define __declspec(mark)
#define __stdcall
#define __cdecl
#include "../msvcrt/startup.c"
#include "../msvcrt/lowio.c"

int nondet_int(void);
_Bool nondet_flag(void);
unsigned char nondet_byte(void);
DWORD nondet_dword(void);

static ThreadData data;

ThreadData *thread_data(void) {
    return &data;
}

void set_errno(int value) {
    data.error = value;
}

/* 引数の誤りの知らせの数。 */
static int told;

void refuse(int error) {
    data.error = error;
    told++;
}

static int held;

void lock_number(int number) {
    __CPROVER_assert(number == EXIT_LOCK1 && held == 0, "登録の錠を一度取る");
    held = 1;
}

void unlock_number(int number) {
    __CPROVER_assert(number == EXIT_LOCK1 && held == 1, "取った錠を外す");
    held = 0;
}

/* 登録の表の塊。広げた塊は別の所に置き、元の中身を写す。 */
#define ROOM 4
static OnExit first[ROOM];
static OnExit moved[ROOM];
static int fails;

void *realloc(void *p, size_t n) {
    int i;
    __CPROVER_assert(held == 1, "錠の中で広げる");
    __CPROVER_assert(p == first && n <= sizeof moved, "呼ぶ側の表を一つ分だけ広げる");
    if (fails) {
        return NULL;
    }
    for (i = 0; i < ROOM; i++) {
        moved[i] = (size_t)i * sizeof(OnExit) < n - sizeof(OnExit) ? first[i] : NULL;
    }
    return moved;
}

/* 三つまでの登録のある表と、確保の成否。 */
/* cbmc::proof unwind(5) */
void crt_dllonexit_appends(void) {
    OnExit function = (OnExit)nondet_dword();
    OnExit *begin = first;
    int count = nondet_int();
    OnExit *end;
    OnExit result;
    int i;
    __CPROVER_assume(count >= 0 && count < ROOM);
    end = first + count;
    fails = nondet_flag();
    for (i = 0; i < count; i++) {
        first[i] = (OnExit)nondet_dword();
    }
    result = __dllonexit(function, &begin, &end);
    __CPROVER_assert(held == 0, "錠を外して戻る");
    if (fails) {
        __CPROVER_assert(result == NULL && begin == first && end == first + count, "失敗なら表を変えない");
        return;
    }
    __CPROVER_assert(result == function && begin == moved && end == moved + count + 1, "表は一つ伸びる");
    __CPROVER_assert(moved[count] == function, "終わりに足す");
    for (i = 0; i < count; i++) {
        __CPROVER_assert(moved[i] == first[i], "前の登録はそのまま");
    }
}

/* 範囲: msvcrt の __p___initenv (CBMC)。任意の番地。 */
/* cbmc::proof unwind(5) */
void crt_initenv_place(void) {
    char **block = (char **)nondet_dword();
    *__p___initenv() = block;
    __CPROVER_assert(__initenv == block, "変数そのものの番地");
}

/* 全ての番号と、その番号の任意の印とハンドル。開いているかを返す。 */
static int any_descriptor(int fd, unsigned char flags, HANDLE handle) {
    data.os_error = 1;
    if (fd < 0 || fd >= 2048) {
        return 0;
    }
    fds[fd].flags = flags;
    fds[fd].handle = handle;
    return (flags & 0x01u) != 0;
}

static void check_error(int refused) {
    __CPROVER_assert(data.error == (refused ? EBADF : 0) && data.os_error == (DWORD)!refused, "断るときだけ EBADF");
    __CPROVER_assert(told == refused, "断るときだけ一度知らせる");
}

/* 範囲: msvcrt の _isatty (CBMC)。全ての番号と、その番号の任意の印。 */
/* cbmc::proof unwind(5) */
void crt_isatty_reads_the_mark(void) {
    int fd = nondet_int();
    unsigned char flags = nondet_byte();
    int open = any_descriptor(fd, flags, NULL);
    __CPROVER_assert(_isatty(fd) == (open && (flags & 0x40u) != 0 ? 0x40 : 0), "文字の装置なら 0x40");
    check_error(!open);
}

/* 範囲: msvcrt の _get_osfhandle (CBMC)。全ての番号と、その番号の任意の印とハンドル。 */
/* cbmc::proof unwind(5) */
void crt_osfhandle_reads_the_handle(void) {
    int fd = nondet_int();
    HANDLE handle = (HANDLE)nondet_dword();
    int open = any_descriptor(fd, nondet_byte(), handle);
    __CPROVER_assert(_get_osfhandle(fd) == (open ? (int)handle : -1), "開いた番号のハンドル");
    check_error(!open || handle == INVALID_HANDLE_VALUE);
}
