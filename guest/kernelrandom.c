/*
 * kernel32 のハンドルと待ち (mutex・セマフォ・イベント・名前で開く・複製・閉じる) へ、乱数の呼び出しの列を当てる。
 *
 * 六つのハンドルの置き場に物を作り、名前を分け合い、写し、閉じ、合図し、待つ。持ったまま終わるスレッドで mutex を
 * 捨てる。待ちは全て期限 0 なので、一つのスレッドで止まらない。一手ごとに、関数の値と最後のエラー、埋まっている置き場を書く。
 * 列は決まった種から作るので、どこで動かしても同じ。
 */
#define OUT_HELD 4096
#include "out.h"

IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owned, LPCSTR name);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);
IMPORT HANDLE WINAPI CreateSemaphoreA(LPVOID security, LONG initial, LONG most, LPCSTR name);
IMPORT BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, LONG count, LONG *previous);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT BOOL WINAPI PulseEvent(HANDLE event);
IMPORT HANDLE WINAPI OpenMutexA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT HANDLE WINAPI OpenEventA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT HANDLE WINAPI OpenSemaphoreA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from, HANDLE source, HANDLE to, HANDLE *target, DWORD access, BOOL inherit, DWORD options);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT DWORD WINAPI WaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD milliseconds);
IMPORT DWORD WINAPI SignalObjectAndWait(HANDLE signal, HANDLE wait, DWORD milliseconds, BOOL alertable);

#define MARK 1234u

/* 置き場の数・一つの列の手の数・列の本数。 */
enum { SLOTS = 6, STEPS = 120, ROUNDS = 8 };

/* 一手。`slot` と `other` は置き場、`kind` は物の種類、`name` は名前 (0 は無し)、`flag` は作り方の旗、`count` は数。 */
typedef struct {
    DWORD act, slot, other, third, kind, name, flag, count;
} OP;

#include "sequence.h"

static HANDLE slots[SLOTS];

static const char *const names[] = {NULL, "sake-random-a", "sake-random-b"};

static void plan(OP *op) {
    op->act = roll(16);
    op->slot = roll(SLOTS);
    op->other = roll(SLOTS);
    op->third = roll(SLOTS);
    op->kind = roll(3);
    op->name = roll(3);
    op->flag = roll(4);
    op->count = roll(4);
}

/* 関数の値と、その直後の最後のエラー。 */
static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" ");
    put_hex(error);
}

static void drop_slot(DWORD at) {
    if (slots[at] != NULL) {
        CloseHandle(slots[at]);
        slots[at] = NULL;
    }
}

/* 持ったまま終わるスレッド。 */
static DWORD WINAPI leaver(LPVOID parameter) {
    return WaitForSingleObject((HANDLE)parameter, 0);
}

static void create(const OP *op) {
    HANDLE made;
    drop_slot(op->slot);
    SetLastError(MARK);
    if (op->kind == 0) {
        made = CreateMutexA(NULL, op->flag & 1, names[op->name]);
    } else if (op->kind == 1) {
        made = CreateSemaphoreA(NULL, (LONG)(op->count % 3), 2, names[op->name]);
    } else {
        made = CreateEventA(NULL, op->flag & 1, (op->flag >> 1) & 1, names[op->name]);
    }
    slots[op->slot] = made;
    answer("create", made != NULL);
}

static void open_named(const OP *op) {
    static const DWORD access[] = {0x001f0003, 0x00100000, 0x00000002, 0x00000000};
    const char *name = names[op->name == 0 ? 1 : op->name];
    HANDLE made;
    drop_slot(op->slot);
    SetLastError(MARK);
    if (op->kind == 0) {
        made = OpenMutexA(access[op->flag], FALSE, name);
    } else if (op->kind == 1) {
        made = OpenSemaphoreA(access[op->flag], FALSE, name);
    } else {
        made = OpenEventA(access[op->flag], FALSE, name);
    }
    slots[op->slot] = made;
    answer("open", made != NULL);
}

static void duplicate(const OP *op) {
    HANDLE source = slots[op->other];
    HANDLE made = NULL;
    /* DUPLICATE_SAME_ACCESS、時々 DUPLICATE_CLOSE_SOURCE を足す。 */
    DWORD options = op->flag == 0 ? 3 : 2;
    BOOL done;
    if (op->slot != op->other) {
        drop_slot(op->slot);
    }
    SetLastError(MARK);
    done = DuplicateHandle(GetCurrentProcess(), source, GetCurrentProcess(), &made, 0, FALSE, options);
    answer("duplicate", (DWORD)done);
    if (options & 1) {
        slots[op->other] = NULL;
    }
    if (done) {
        slots[op->slot] = made;
    }
}

static void wait_many(const OP *op) {
    HANDLE list[3];
    list[0] = slots[op->slot];
    list[1] = slots[op->other];
    list[2] = slots[op->third];
    SetLastError(MARK);
    answer("many", WaitForMultipleObjects(2 + (op->count & 1), list, op->flag & 1, 0));
}

static void release_semaphore(const OP *op) {
    LONG before = -1;
    BOOL done;
    SetLastError(MARK);
    done = ReleaseSemaphore(slots[op->slot], (LONG)op->count, &before);
    answer("post", (DWORD)done);
    put(" ");
    put_hex((DWORD)before);
}

static void leave(const OP *op) {
    DWORD code = 0;
    HANDLE thread = CreateThread(NULL, 0, leaver, slots[op->slot], 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    GetExitCodeThread(thread, &code);
    CloseHandle(thread);
    SetLastError(MARK);
    answer("leave", code);
}

static void run(const OP *op) {
    HANDLE at = slots[op->slot];
    switch (op->act) {
    case 0:
    case 1:
        create(op);
        break;
    case 2:
        open_named(op);
        break;
    case 3:
        SetLastError(MARK);
        answer("close", (DWORD)CloseHandle(at));
        slots[op->slot] = NULL;
        break;
    case 4:
        duplicate(op);
        break;
    case 5:
    case 6:
        SetLastError(MARK);
        answer("wait", WaitForSingleObject(at, 0));
        break;
    case 7:
        wait_many(op);
        break;
    case 8:
        SetLastError(MARK);
        answer("set", (DWORD)SetEvent(at));
        break;
    case 9:
        SetLastError(MARK);
        answer("reset", (DWORD)ResetEvent(at));
        break;
    case 10:
        SetLastError(MARK);
        answer("pulse", (DWORD)PulseEvent(at));
        break;
    case 11:
        release_semaphore(op);
        break;
    case 12:
    case 13:
        SetLastError(MARK);
        answer("unlock", (DWORD)ReleaseMutex(at));
        break;
    case 14:
        SetLastError(MARK);
        answer("signalwait", SignalObjectAndWait(at, slots[op->other], 0, FALSE));
        break;
    default:
        leave(op);
        break;
    }
}

static void all(void) {
    DWORD at;
    char seen[SLOTS + 1];
    for (at = 0; at < SLOTS; at++) {
        seen[at] = slots[at] != NULL ? 'o' : '-';
    }
    seen[SLOTS] = 0;
    put(" ");
    put(seen);
    put("\r\n");
}

static void fresh(void) {
}

static void drop(void) {
    DWORD at;
    for (at = 0; at < SLOTS; at++) {
        drop_slot(at);
    }
}

void entry(void) {
    begin("kernelrandom");
    play(ROUNDS);
    finish("kernelrandom");
}
