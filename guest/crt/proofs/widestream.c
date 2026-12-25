/*
 * guest/crt/msvcrt/widestream.c と buffer.c (fill_units・flush_units) の証明 (CBMC)。Windows の結果と同じことは
 * guest/crtgetwc.golden が見る。ここでは、任意の緩衝の状態 (残り・位置・印) と任意の読み書きの結果で、緩衝の外に触れず、
 * 緩衝の中を指し続けることを示す。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"

#define ROOM 6

DWORD nondet_dword(void);

static int text;

int fd_is_text(int fd) {
    (void)fd;
    return text;
}

int fd_is_device(int fd) {
    (void)fd;
    return nondet_dword() & 1u;
}

int fd_flags(int fd) {
    (void)fd;
    return (int)(nondet_dword() & 0xFFu);
}

int read_fd(int fd, void *to, unsigned int room) {
    int got = (int)nondet_dword();
    unsigned int at;
    (void)fd;
    __CPROVER_assume(got >= -1 && got <= (int)room);
    for (at = 0; (int)at < got; at++) {
        ((char *)to)[at] = (char)nondet_dword();
    }
    return got;
}

int write_fd(int fd, const void *from, unsigned int size) {
    unsigned int at;
    char sum = 0;
    (void)fd;
    for (at = 0; at < size; at++) {
        sum ^= ((const char *)from)[at];
    }
    return nondet_dword() != 0 ? (int)size : (int)(nondet_dword() % (size + 1));
}

long lseek_fd(int fd, long offset, int whence) {
    (void)fd;
    (void)offset;
    (void)whence;
    return (long)nondet_dword();
}

void set_errno(int value) {
    (void)value;
}

void invalid_parameter(void) {}

FILE _iob[20];

int in_use(const FILE *stream) {
    return (stream->_flag & (IOREAD | IOWRT | IORW)) != 0;
}

void lock_stream(FILE *stream) {
    (void)stream;
}

void unlock_stream(FILE *stream) {
    (void)stream;
}

int wctomb(char *to, WCHAR unit) {
    if (unit > 0xFF) {
        return -1;
    }
    *to = (char)unit;
    return 1;
}

void *memcpy(void *to, const void *from, size_t n) {
    size_t at;
    for (at = 0; at < n; at++) {
        ((char *)to)[at] = ((const char *)from)[at];
    }
    return to;
}

#include "../msvcrt/buffer.c"
#include "../msvcrt/widestream.c"


static char buffer[ROOM];

/* 緩衝を持つ、開いた流れの任意の状態。 */
static FILE any_stream(void) {
    FILE stream = {0};
    int size = (int)nondet_dword();
    int at = (int)nondet_dword();
    int count = (int)nondet_dword();
    __CPROVER_assume(size >= 2 && size <= ROOM && (size & 1) == 0);
    __CPROVER_assume(at >= 0 && at <= size && count >= 0 && count <= size - at);
    stream._base = buffer;
    stream._ptr = buffer + at;
    stream._cnt = count;
    stream._bufsiz = size;
    stream._flag = (int)(nondet_dword() & 0xFFFFu) | IOMYBUF;
    return stream;
}

static void stays_inside(const FILE *stream) {
    long at = stream->_ptr - stream->_base;
    __CPROVER_assert(at >= 0 && at <= stream->_bufsiz, "位置は緩衝の中");
    __CPROVER_assert(stream->_cnt <= stream->_bufsiz - at, "残りは緩衝に収まる");
}

/* 範囲: msvcrt の C (CBMC)。6 バイトまでの緩衝の任意の状態と、任意の読みの結果。 */
/* cbmc::proof unwind(8) */
void msvcrt_fgetwc_inside(void) {
    FILE stream = any_stream();
    int had = stream._cnt;
    const char *at = stream._ptr;
    WCHAR unit;
    text = (int)(nondet_dword() & 1u);
    unit = fgetwc(&stream);
    stays_inside(&stream);
    if (!text && had >= 2) {
        __CPROVER_assert(unit == (WCHAR)((unsigned char)at[0] | ((unsigned char)at[1] << 8)), "次の 2 バイト");
    }
}

/* 範囲: msvcrt の C (CBMC)。6 バイトまでの緩衝の任意の状態と、任意の単位と書きの結果。 */
/* cbmc::proof unwind(8) */
void msvcrt_fputwc_inside(void) {
    FILE stream = any_stream();
    WCHAR unit = (WCHAR)nondet_dword();
    WCHAR put;
    text = (int)(nondet_dword() & 1u);
    put = fputwc(unit, &stream);
    stays_inside(&stream);
    __CPROVER_assert(put == unit || put == WEOF, "書いた単位か WEOF");
}
