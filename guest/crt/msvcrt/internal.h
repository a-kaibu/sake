/*
 * sake の msvcrt.dll の部品の間で共有する宣言。部品 (guest/crt/msvcrt/ の .c) は guest/crt/msvcrt.c が
 * 一つの翻訳単位にまとめる。
 */
#ifndef SAKE_CRT_INTERNAL_H
#define SAKE_CRT_INTERNAL_H

#include "../../win.h"

typedef unsigned int size_t;

typedef struct {
    LPVOID debug_info;
    long lock_count;
    long recursion_count;
    HANDLE owning_thread;
    HANDLE lock_semaphore;
    DWORD spin_count;
} CRITICAL_SECTION;

IMPORT void WINAPI InitializeCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI DeleteCriticalSection(CRITICAL_SECTION *section);

/* 確保 (heap.c)。 */
extern CRITICAL_SECTION heap_lock;
void *allocate(size_t n);
void *malloc(size_t n);
void free(void *p);

/* メモリと文字列 (string.c)。 */
void *memcpy(void *to, const void *from, size_t n);
void *memset(void *to, int value, size_t n);
size_t strlen(const char *s);
int strncmp(const char *a, const char *b, size_t n);

/* 文字の種類 (ctype.c)。 */
int isspace(int c);
int tolower(int c);
int toupper(int c);

/* sake だけが持つ関数: 扱わない使い方で実行を止める (crates/sake/src/win/crt.rs の CASES の組)。 */
IMPORT void WINAPI CrtUnsupported(const char *api, const char *what);

/* 文字列 (string.c)。 */
char *strchr(const char *s, int c);

/* スレッドごとのデータ (thread.c)。 */
#define EINVAL 22
#define ERANGE 34
void set_errno(int value);

#endif
