/*
 * スレッドの置き場の土台 (lane.c) の宣言: 使う kernel32 の関数と kernelbase.c の関数、仕事を動かすスレッドの道、期限の列、
 * 対象を待つスレッド。昔からの形の関数 (pool.c) と新しい形の関数 (threadpool.c) が、同じ土台の上にある。
 *
 * どの状態も錠 pool_lock の中で読み書きし、頼まれた関数は錠の外で呼ぶ。
 */
#ifndef SAKE_CRT_LANE_H
#define SAKE_CRT_LANE_H

typedef unsigned int DWORD;
typedef int BOOL;
typedef void *HANDLE;
typedef void *LPVOID;
typedef const char *LPCSTR;
/* 折り返さないミリ秒の時刻。 */
typedef unsigned long long MILLIS;

#define WINAPI __stdcall
/* 証明 (guest/crt/proofs/ の pool.c と threadpool.c) は、互換層の口を自分で置く。 */
#ifdef SAKE_PROOF
#define IMPORT
#else
#define IMPORT __declspec(dllimport)
/* 道の仕事の優先の数 (0 が先)。 */
#define PRIORITIES 3u
#define ORDINARY 1u

/* 一つの待つスレッドが受け持つ対象の数 (WaitForMultipleObjects の 64 個から、起こすイベントを除く)。 */
#define WATCHES 63u

typedef struct Job Job;
typedef struct Lane Lane;
typedef struct Alarm Alarm;
typedef struct Watch Watch;
typedef struct Watcher Watcher;

/* 道に並ぶ一つの仕事。run は錠を持って呼ばれ、頼まれた関数を呼ぶ間だけ手放して、持って戻る。 */
struct Job {
    Job *next;
    void (*run)(Job *job);
    void *owner;
    DWORD priority;
};

/* 仕事の列と、それを動かすスレッド。 */
struct Lane {
    /* 見張る道の次。 */
    Lane *beside;
    Job *first[PRIORITIES];
    Job *last[PRIORITIES];
    DWORD queued;
    /* 仕事を待っているスレッドと、全てのスレッドの数。 */
    DWORD idle;
    DWORD threads;
    /* 進まないかを見ずに増やす数、上限と下限 (上限より下限が大きければ、下限が上限になる)。 */
    DWORD ready;
    DWORD most;
    DWORD least;
    /* 最後に仕事を取るかスレッドを足した時刻。 */
    MILLIS moved;
    volatile DWORD wake;
    /* この道で動く物の数と、閉じたか (閉じた道は、並んだ仕事を始めない)。 */
    DWORD users;
    BOOL closed;
};

/* 期限。ring は錠を持って、列から外した後で呼ばれる。 */
struct Alarm {
    Alarm *later;
    MILLIS due;
    BOOL armed;
    void (*ring)(void *owner, MILLIS due, MILLIS at);
    void *owner;
};

/* 待つスレッドに頼む一つの対象。answer は錠を持って呼ばれ、待ち続けるなら次の due、もう待たないなら leaving を書く。 */
struct Watch {
    HANDLE object;
    /* 時間切れの時刻 (NEVER なら無い)。 */
    MILLIS due;
    void (*answer)(void *owner, BOOL timed_out, MILLIS at);
    void *owner;
    Watcher *watcher;
    BOOL leaving;
};

#define NEVER (~(MILLIS)0)

extern volatile DWORD pool_lock;
/* どの置き場も指さない仕事の道。 */
extern Lane common_lane;

void lock_pool(void);
void unlock_pool(void);
void sleep_in_pool(volatile DWORD *variable);
LPVOID take_memory(DWORD size);
void give_memory(LPVOID block);
MILLIS now(void);
MILLIS next_due(MILLIS due, DWORD period, MILLIS at);

void append(Lane *lane, Job *job);
BOOL withdraw(Lane *lane, const Job *job);
void man(Lane *lane, BOOL eager);
BOOL staffed(Lane *lane);
BOOL grow(Lane *lane);
DWORD limit(const Lane *lane);
void resize(Lane *lane);
void open_lane(Lane *lane);
void leave_lane(Lane *lane);

void arm(Alarm *alarm, MILLIS due);
void disarm(Alarm *alarm);

BOOL join(Watch *watch, MILLIS due);
void leave(Watch *watch);

#endif
#define TRUE 1
#define FALSE 0
#define INFINITE 0xFFFFFFFFu
#define INVALID_HANDLE_VALUE ((HANDLE)0xFFFFFFFFu)

#define ERROR_SUCCESS 0u
#define ERROR_INVALID_HANDLE 6u
#define ERROR_NOT_ENOUGH_MEMORY 8u
#define ERROR_INVALID_PARAMETER 87u
#define ERROR_IO_PENDING 997u

#define HEAP_ZERO_MEMORY 8u
#define WAIT_FAILED 0xFFFFFFFFu
#define WAIT_ABANDONED_0 0x80u

typedef DWORD(WINAPI *THREAD_START)(LPVOID parameter);

IMPORT HANDLE WINAPI CreateThread(LPVOID security, DWORD stack, THREAD_START start, LPVOID parameter, DWORD flags, DWORD *id);
IMPORT HANDLE WINAPI CreateEventA(LPVOID security, BOOL manual, BOOL initial, LPCSTR name);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT DWORD WINAPI WaitForMultipleObjects(DWORD count, const HANDLE *objects, BOOL all, DWORD milliseconds);
IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, DWORD size);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, LPVOID block);
IMPORT void WINAPI CrtUnsupported(const char *api, const char *what);

DWORD WINAPI GetLastError(void);
void WINAPI SetLastError(DWORD code);
DWORD WINAPI timeGetTime(void);
void WINAPI AcquireSRWLockExclusive(volatile DWORD *lock);
void WINAPI ReleaseSRWLockExclusive(volatile DWORD *lock);
BOOL WINAPI SleepConditionVariableSRW(volatile DWORD *variable, volatile DWORD *lock, DWORD milliseconds, DWORD flags);
void WINAPI WakeConditionVariable(volatile DWORD *variable);
void WINAPI WakeAllConditionVariable(volatile DWORD *variable);

/* 道の仕事の優先の数 (0 が先)。 */
#define PRIORITIES 3u
#define ORDINARY 1u

/* 一つの待つスレッドが受け持つ対象の数 (WaitForMultipleObjects の 64 個から、起こすイベントを除く)。 */
#define WATCHES 63u

typedef struct Job Job;
typedef struct Lane Lane;
typedef struct Alarm Alarm;
typedef struct Watch Watch;
typedef struct Watcher Watcher;

/* 道に並ぶ一つの仕事。run は錠を持って呼ばれ、頼まれた関数を呼ぶ間だけ手放して、持って戻る。 */
struct Job {
    Job *next;
    void (*run)(Job *job);
    void *owner;
    DWORD priority;
};

/* 仕事の列と、それを動かすスレッド。 */
struct Lane {
    /* 見張る道の次。 */
    Lane *beside;
    Job *first[PRIORITIES];
    Job *last[PRIORITIES];
    DWORD queued;
    /* 仕事を待っているスレッドと、全てのスレッドの数。 */
    DWORD idle;
    DWORD threads;
    /* 進まないかを見ずに増やす数、上限と下限 (上限より下限が大きければ、下限が上限になる)。 */
    DWORD ready;
    DWORD most;
    DWORD least;
    /* 最後に仕事を取るかスレッドを足した時刻。 */
    MILLIS moved;
    volatile DWORD wake;
    /* この道で動く物の数と、閉じたか (閉じた道は、並んだ仕事を始めない)。 */
    DWORD users;
    BOOL closed;
};

/* 期限。ring は錠を持って、列から外した後で呼ばれる。 */
struct Alarm {
    Alarm *later;
    MILLIS due;
    BOOL armed;
    void (*ring)(void *owner, MILLIS due, MILLIS at);
    void *owner;
};

/* 待つスレッドに頼む一つの対象。answer は錠を持って呼ばれ、待ち続けるなら次の due、もう待たないなら leaving を書く。 */
struct Watch {
    HANDLE object;
    /* 時間切れの時刻 (NEVER なら無い)。 */
    MILLIS due;
    void (*answer)(void *owner, BOOL timed_out, MILLIS at);
    void *owner;
    Watcher *watcher;
    BOOL leaving;
};

#define NEVER (~(MILLIS)0)

extern volatile DWORD pool_lock;
/* どの置き場も指さない仕事の道。 */
extern Lane common_lane;

void lock_pool(void);
void unlock_pool(void);
void sleep_in_pool(volatile DWORD *variable);
LPVOID take_memory(DWORD size);
void give_memory(LPVOID block);
MILLIS now(void);
MILLIS next_due(MILLIS due, DWORD period, MILLIS at);

void append(Lane *lane, Job *job);
BOOL withdraw(Lane *lane, const Job *job);
void man(Lane *lane, BOOL eager);
BOOL staffed(Lane *lane);
BOOL grow(Lane *lane);
DWORD limit(const Lane *lane);
void resize(Lane *lane);
void open_lane(Lane *lane);
void leave_lane(Lane *lane);

void arm(Alarm *alarm, MILLIS due);
void disarm(Alarm *alarm);

BOOL join(Watch *watch, MILLIS due);
void leave(Watch *watch);

#endif
