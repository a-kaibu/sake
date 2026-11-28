/*
 * sake の msvcrt.dll: Windows の msvcrt.dll の関数を、ゲストの中で動く C で作る。互換層 (Rust) の
 * 関数の表ではなく、普通の DLL としてゲストのメモリに置き、kernel32 の関数だけを呼ぶ。
 *
 * どの関数も Windows 実機の msvcrt.dll と同じ結果になることを、guest/crt.golden の行で確かめる
 * (docs/crt.toml の台帳が、関数ごとに確かめた行を持つ)。
 *
 * 確保 (malloc など) は VirtualAlloc で取った領域を自分で分ける。返すアドレスは 8 バイトの境に
 * 揃える (Windows の msvcrt と同じ)。アドレスの値そのものは実機と違うが、ゲストへ見せる約束
 * (揃え、中身、NULL を返す場合) は同じ。
 */
#include "../win.h"

typedef unsigned int size_t;

/* 浮動小数点数を使うオブジェクトが参照する印 (C のランタイムが置くもの)。 */
int _fltused = 0;

/* ---- 確保 ---------------------------------------------------------------------------------- */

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

/* 一つの塊の前に置く印。size は印を含む塊の大きさ (8 の倍数)。空いた塊は、次の空いた塊を
 * 中身の先頭に置く (アドレスの順)。 */
typedef struct Block {
    size_t size;
    size_t used;
} Block;

typedef struct Free {
    Block head;
    struct Free *next;
} Free;

#define HEADER ((size_t)sizeof(Block))
#define CHUNK (1024u * 1024u)
/* これより大きい要求は、確保できない (VirtualAlloc の上限より手前で NULL を返す)。 */
#define LARGEST (0x7FFFFFF0u)

static CRITICAL_SECTION heap_lock;
static Free *free_list;

static size_t round_up(size_t n) {
    return (n + 7u) & ~7u;
}

/* 空いた塊を、アドレスの順に入れ、隣の空いた塊とつなぐ。 */
static void insert_free(Free *block) {
    Free **at = &free_list;
    Free *before = NULL;
    while (*at != NULL && *at < block) {
        before = *at;
        at = &(*at)->next;
    }
    block->head.used = 0;
    block->next = *at;
    *at = block;
    if (block->next != NULL && (char *)block + block->head.size == (char *)block->next) {
        block->head.size += block->next->head.size;
        block->next = block->next->next;
    }
    if (before != NULL && (char *)before + before->head.size == (char *)block) {
        before->head.size += block->head.size;
        before->next = block->next;
    }
}

/* 新しい領域を取り、空いた塊として入れる。 */
static int grow(size_t need) {
    size_t size = need > CHUNK ? round_up(need) : CHUNK;
    Free *block = (Free *)VirtualAlloc(NULL, size, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    if (block == NULL) {
        return 0;
    }
    block->head.size = size;
    insert_free(block);
    return 1;
}

/* 少なくとも total バイト (印を含む) の塊を空いた列から取る。無ければ NULL。 */
static Block *take(size_t total) {
    Free **at = &free_list;
    while (*at != NULL) {
        Free *block = *at;
        if (block->head.size >= total) {
            if (block->head.size - total >= (size_t)sizeof(Free)) {
                Free *rest = (Free *)((char *)block + total);
                rest->head.size = block->head.size - total;
                rest->head.used = 0;
                rest->next = block->next;
                *at = rest;
                block->head.size = total;
            } else {
                *at = block->next;
            }
            block->head.used = 1;
            return &block->head;
        }
        at = &block->next;
    }
    return NULL;
}

static void *allocate(size_t n) {
    size_t total;
    Block *block;
    if (n > LARGEST - HEADER) {
        return NULL;
    }
    total = round_up(n + HEADER);
    if (total < (size_t)sizeof(Free)) {
        total = (size_t)sizeof(Free);
    }
    EnterCriticalSection(&heap_lock);
    block = take(total);
    if (block == NULL && grow(total)) {
        block = take(total);
    }
    LeaveCriticalSection(&heap_lock);
    return block == NULL ? NULL : (char *)block + HEADER;
}

static Block *block_of(void *p) {
    return (Block *)((char *)p - HEADER);
}

void *memcpy(void *to, const void *from, size_t n);
void *memset(void *to, int value, size_t n);

void *malloc(size_t n) {
    return allocate(n);
}

void free(void *p) {
    if (p == NULL) {
        return;
    }
    EnterCriticalSection(&heap_lock);
    insert_free((Free *)block_of(p));
    LeaveCriticalSection(&heap_lock);
}

void *calloc(size_t count, size_t size) {
    void *p;
    if (size != 0 && count > LARGEST / size) {
        return NULL;
    }
    p = allocate(count * size);
    if (p != NULL) {
        memset(p, 0, count * size);
    }
    return p;
}

void *realloc(void *p, size_t n) {
    void *moved;
    size_t have;
    if (p == NULL) {
        return allocate(n);
    }
    if (n == 0) {
        free(p);
        return NULL;
    }
    have = block_of(p)->size - HEADER;
    if (n <= have) {
        return p;
    }
    moved = allocate(n);
    if (moved == NULL) {
        return NULL;
    }
    memcpy(moved, p, have);
    free(p);
    return moved;
}

/* ---- メモリと文字列 ------------------------------------------------------------------------ */

void *memcpy(void *to, const void *from, size_t n) {
    unsigned char *d = (unsigned char *)to;
    const unsigned char *s = (const unsigned char *)from;
    while (n-- != 0) {
        *d++ = *s++;
    }
    return to;
}

void *memmove(void *to, const void *from, size_t n) {
    unsigned char *d = (unsigned char *)to;
    const unsigned char *s = (const unsigned char *)from;
    if (d <= s || d >= s + n) {
        while (n-- != 0) {
            *d++ = *s++;
        }
    } else {
        d += n;
        s += n;
        while (n-- != 0) {
            *--d = *--s;
        }
    }
    return to;
}

void *memset(void *to, int value, size_t n) {
    unsigned char *d = (unsigned char *)to;
    while (n-- != 0) {
        *d++ = (unsigned char)value;
    }
    return to;
}

int memcmp(const void *a, const void *b, size_t n) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    for (; n != 0; n--, x++, y++) {
        if (*x != *y) {
            return *x < *y ? -1 : 1;
        }
    }
    return 0;
}

void *memchr(const void *p, int value, size_t n) {
    const unsigned char *s = (const unsigned char *)p;
    for (; n != 0; n--, s++) {
        if (*s == (unsigned char)value) {
            return (void *)s;
        }
    }
    return NULL;
}

size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n] != 0) {
        n++;
    }
    return n;
}

int strcmp(const char *a, const char *b) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    while (*x != 0 && *x == *y) {
        x++;
        y++;
    }
    return *x == *y ? 0 : (*x < *y ? -1 : 1);
}

int strncmp(const char *a, const char *b, size_t n) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    for (; n != 0; n--, x++, y++) {
        if (*x != *y) {
            return (int)*x - (int)*y;
        }
        if (*x == 0) {
            return 0;
        }
    }
    return 0;
}

char *strcpy(char *to, const char *from) {
    char *d = to;
    while ((*d++ = *from++) != 0) {
    }
    return to;
}

char *strncpy(char *to, const char *from, size_t n) {
    char *d = to;
    for (; n != 0 && *from != 0; n--) {
        *d++ = *from++;
    }
    for (; n != 0; n--) {
        *d++ = 0;
    }
    return to;
}

char *strcat(char *to, const char *from) {
    strcpy(to + strlen(to), from);
    return to;
}

char *strchr(const char *s, int c) {
    for (;; s++) {
        if (*s == (char)c) {
            return (char *)s;
        }
        if (*s == 0) {
            return NULL;
        }
    }
}

char *strrchr(const char *s, int c) {
    const char *last = NULL;
    for (;; s++) {
        if (*s == (char)c) {
            last = s;
        }
        if (*s == 0) {
            return (char *)last;
        }
    }
}

char *strstr(const char *haystack, const char *needle) {
    size_t n = strlen(needle);
    if (n == 0) {
        return (char *)haystack;
    }
    for (; *haystack != 0; haystack++) {
        if (*haystack == *needle && strncmp(haystack, needle, n) == 0) {
            return (char *)haystack;
        }
    }
    return NULL;
}

char *_strdup(const char *s) {
    size_t n = strlen(s) + 1;
    char *copy = (char *)allocate(n);
    if (copy != NULL) {
        memcpy(copy, s, n);
    }
    return copy;
}

/* ---- 文字の種類 ("C" のロケール) ---------------------------------------------------------- */

int tolower(int c) {
    return c >= 'A' && c <= 'Z' ? c + ('a' - 'A') : c;
}

int toupper(int c) {
    return c >= 'a' && c <= 'z' ? c - ('a' - 'A') : c;
}

/* msvcrt の文字の種類の表の _SPACE と _HEX のビット。 */
#define SPACE_BIT 0x08
#define HEX_BIT 0x80

int isspace(int c) {
    return (c == ' ' || (c >= '\t' && c <= '\r')) ? SPACE_BIT : 0;
}

int isxdigit(int c) {
    return ((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F')) ? HEX_BIT : 0;
}

int _stricmp(const char *a, const char *b) {
    int x;
    int y;
    do {
        x = tolower((unsigned char)*a++);
        y = tolower((unsigned char)*b++);
    } while (x != 0 && x == y);
    return x == y ? 0 : (x < y ? -1 : 1);
}

/* ---- 初期化 -------------------------------------------------------------------------------- */

#define DLL_PROCESS_ATTACH 1
#define DLL_PROCESS_DETACH 0

BOOL WINAPI DllMain(HANDLE instance, DWORD reason, LPVOID reserved) {
    (void)instance;
    (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        InitializeCriticalSection(&heap_lock);
    } else if (reason == DLL_PROCESS_DETACH) {
        DeleteCriticalSection(&heap_lock);
    }
    return TRUE;
}
