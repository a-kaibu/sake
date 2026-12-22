/* pool.c の宣言: 使う kernel32 の関数と、kernelbase.c の関数。 */
#ifndef SAKE_CRT_POOL_H
#define SAKE_CRT_POOL_H

typedef unsigned int DWORD;
typedef int BOOL;
typedef void *HANDLE;
typedef void *LPVOID;
typedef const char *LPCSTR;
/* 折り返さないミリ秒の時刻。 */
typedef unsigned long long MILLIS;

#define WINAPI __stdcall
/* 証明 (guest/crt/proofs/pool.c) は、互換層の口を自分で置く。 */
#ifdef SAKE_PROOF
#define IMPORT
#else
#define IMPORT __declspec(dllimport)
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

#define WT_EXECUTEINWAITTHREAD 0x4u
#define WT_EXECUTEONLYONCE 0x8u
#define WT_EXECUTELONGFUNCTION 0x10u
#define WT_EXECUTEINTIMERTHREAD 0x20u

typedef DWORD(WINAPI *THREAD_START)(LPVOID parameter);
typedef void(WINAPI *WAIT_OR_TIMER)(LPVOID parameter, BOOL timed_out);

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

#endif
