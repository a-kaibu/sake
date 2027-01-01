#include "internal.h"

/* ---- 確保 ---------------------------------------------------------------------------------- */


/* 一つの塊の前に置く印。size は印を含む塊の大きさ (印の大きさの倍数)、used は空いた塊では 0、使う塊では頼まれた大きさに 1 を
 * 足した値 (_msize が返す)。空いた塊は、次の空いた塊を中身の先頭に置く (アドレスの順)。 */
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

CRITICAL_SECTION heap_lock;
static Free *free_list;

static size_t round_up(size_t n) {
    /* 確保する番地は印の大きさに揃う (Windows と同じく 32 ビットは 8、64 ビットは 16)。 */
    return (n + HEADER - 1u) & ~(HEADER - 1u);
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

void *allocate(size_t n) {
    size_t total;
    Block *block;
    if (n > LARGEST - HEADER) {
        return NULL;
    }
    /* msvcrt は 0 バイトの要求にも 1 バイトを確保する (_msize は 1)。 */
    if (n == 0) {
        n = 1;
    }
    total = round_up(n + HEADER);
    if (total < (size_t)sizeof(Free)) {
        total = round_up((size_t)sizeof(Free));
    }
    EnterCriticalSection(&heap_lock);
    block = take(total);
    if (block == NULL && grow(total)) {
        block = take(total);
    }
    LeaveCriticalSection(&heap_lock);
    if (block == NULL) {
        return NULL;
    }
    block->used = n + 1u;
    return (char *)block + HEADER;
}

static Block *block_of(void *p) {
    return (Block *)((char *)p - HEADER);
}

/* 取れなければ errno を ENOMEM にする。allocate は、errno の置き場 (スレッドのデータ) を取るのにも使うので、errno に触れない。 */
static void *or_no_memory(void *p) {
    if (p == NULL) {
        set_errno(ENOMEM);
    }
    return p;
}

void *malloc(size_t n) {
    return or_no_memory(allocate(n));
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
        refuse(ENOMEM);
        return NULL;
    }
    p = malloc(count * size);
    if (p != NULL) {
        memset(p, 0, count * size);
    }
    return p;
}

void *realloc(void *p, size_t n) {
    void *moved;
    size_t have;
    if (p == NULL) {
        return malloc(n);
    }
    if (n == 0) {
        free(p);
        return NULL;
    }
    have = block_of(p)->size - HEADER;
    if (n <= have) {
        block_of(p)->used = n + 1u;
        return p;
    }
    moved = malloc(n);
    if (moved == NULL) {
        return NULL;
    }
    memcpy(moved, p, have);
    free(p);
    return moved;
}

/* 頼まれた大きさ。NULL は引数の誤り。 */
size_t _msize(void *p) {
    if (p == NULL) {
        invalid_parameter();
        return (size_t)-1;
    }
    return block_of(p)->used - 1u;
}

/* ---- 揃えた確保 (_aligned_malloc) ----------------------------------------------------------- */

/* 揃えた番地の直前に置く印。raw は allocate の返した番地、size は頼まれた大きさ。 */
typedef struct {
    void *raw;
    size_t size;
} Aligned;

static Aligned *aligned_of(void *p) {
    return (Aligned *)p - 1;
}

/* alignment (2 のべきか 0) の倍数の番地に size バイト。それ以外は NULL と EINVAL。 */
void *_aligned_malloc(size_t size, size_t alignment) {
    char *raw;
    char *at;
    if ((alignment & (alignment - 1u)) != 0) {
        invalid_parameter();
        return NULL;
    }
    if (alignment < sizeof(void *)) {
        alignment = sizeof(void *);
    }
    if (size > LARGEST - sizeof(Aligned) - alignment) {
        set_errno(ENOMEM);
        return NULL;
    }
    raw = (char *)malloc(size + sizeof(Aligned) + alignment);
    if (raw == NULL) {
        return NULL;
    }
    at = raw + sizeof(Aligned);
    at += (alignment - ((size_t)at & (alignment - 1u))) & (alignment - 1u);
    aligned_of(at)->raw = raw;
    aligned_of(at)->size = size;
    return at;
}

void _aligned_free(void *p) {
    if (p != NULL) {
        free(aligned_of(p)->raw);
    }
}

/* 中身を残して大きさと揃えを変える。p が NULL なら確保、size が 0 なら解放して NULL。 */
void *_aligned_realloc(void *p, size_t size, size_t alignment) {
    void *moved;
    size_t have;
    if (p == NULL) {
        return _aligned_malloc(size, alignment);
    }
    if (size == 0) {
        _aligned_free(p);
        return NULL;
    }
    moved = _aligned_malloc(size, alignment);
    if (moved != NULL) {
        have = aligned_of(p)->size;
        memcpy(moved, p, have < size ? have : size);
        _aligned_free(p);
    }
    return moved;
}
