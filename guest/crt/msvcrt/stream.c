#include "internal.h"

/* ---- 流れ (FILE) の作りと緩衝 ----------------------------------------------------------------- */

/* FILE は Windows の msvcrt と同じ 32 バイトの並びで、印 (_flag) の値も同じ (getc・putc・feof を
 * マクロで展開したプログラムが直に読み書きする)。初めの 20 個は _iob で、それより後は確保する。
 * 緩衝の大きさ、緩衝を作る時、書き出す時、ftell の数え方は msvcrt の _filbuf・_flsbuf・_ftell と同じ。 */

#define IOB_ENTRIES 20
#define STREAM_LIMIT 512
#define INTERNAL_BUFSIZ 4096
#define SMALL_BUFSIZ 512

#define MODE_BAD 0
#define MODE_OK 1
#define MODE_FLAGS 2

static char stdin_buffer[INTERNAL_BUFSIZ];

FILE _iob[IOB_ENTRIES] = {
    {stdin_buffer, 0, stdin_buffer, IOREAD | IOYOURBUF, 0, 0, INTERNAL_BUFSIZ, NULL},
    {NULL, 0, NULL, IOWRT, 1, 0, 0, NULL},
    {NULL, 0, NULL, IOWRT, 2, 0, 0, NULL},
};

/* _iob の後の流れは、流れと錠を一つに確保する。 */
typedef struct {
    FILE file;
    CRITICAL_SECTION lock;
} FileWithLock;

static CRITICAL_SECTION iob_locks[IOB_ENTRIES];
static FILE *streams[STREAM_LIMIT];
static CRITICAL_SECTION scan_lock;
/* stdout と stderr が端末のとき、一つの呼び出しの間だけ使う緩衝。 */
static char *std_buffers[2];

static int stdio_start(void) {
    int i;
    InitializeCriticalSection(&scan_lock);
    for (i = 0; i < IOB_ENTRIES; i++) {
        InitializeCriticalSection(&iob_locks[i]);
        streams[i] = &_iob[i];
    }
    return 1;
}

static CRITICAL_SECTION *lock_of(FILE *stream) {
    if (stream >= _iob && stream < _iob + IOB_ENTRIES) {
        return &iob_locks[stream - _iob];
    }
    return &((FileWithLock *)stream)->lock;
}

void lock_stream(FILE *stream) {
    EnterCriticalSection(lock_of(stream));
}

void unlock_stream(FILE *stream) {
    LeaveCriticalSection(lock_of(stream));
}

int in_use(const FILE *stream) {
    return (stream->_flag & (IOREAD | IOWRT | IORW)) != 0;
}

static int any_buffer(const FILE *stream) {
    return (stream->_flag & (IOMYBUF | IONBF | IOYOURBUF)) != 0;
}

static int big_buffer(const FILE *stream) {
    return (stream->_flag & (IOMYBUF | IOYOURBUF)) != 0;
}

/* 使っていない流れを錠をかけて返す。無ければ NULL。 */
FILE *take_stream(void) {
    FILE *found = NULL;
    int i;
    EnterCriticalSection(&scan_lock);
    for (i = 0; i < STREAM_LIMIT; i++) {
        if (streams[i] == NULL) {
            FileWithLock *made = (FileWithLock *)allocate(sizeof(FileWithLock));
            if (made != NULL) {
                memset(made, 0, sizeof(FileWithLock));
                InitializeCriticalSection(&made->lock);
                streams[i] = &made->file;
                lock_stream(&made->file);
                found = &made->file;
            }
            break;
        }
        if (!in_use(streams[i])) {
            lock_stream(streams[i]);
            if (!in_use(streams[i])) {
                found = streams[i];
                break;
            }
            unlock_stream(streams[i]);
        }
    }
    if (found != NULL) {
        found->_flag = 0;
        found->_cnt = 0;
        found->_tmpfname = found->_ptr = found->_base = NULL;
        found->_file = -1;
    }
    LeaveCriticalSection(&scan_lock);
    return found;
}

static void get_buffer(FILE *stream) {
    stream->_base = (char *)malloc(INTERNAL_BUFSIZ);
    if (stream->_base != NULL) {
        stream->_flag |= IOMYBUF;
        stream->_bufsiz = INTERNAL_BUFSIZ;
    } else {
        stream->_flag |= IONBF;
        stream->_base = (char *)&stream->_charbuf;
        stream->_bufsiz = 2;
    }
    stream->_ptr = stream->_base;
    stream->_cnt = 0;
}

void free_buffer(FILE *stream) {
    if ((stream->_flag & IOMYBUF) != 0) {
        free(stream->_base);
        stream->_flag &= ~(IOMYBUF | IOSETVBUF);
        stream->_base = stream->_ptr = NULL;
        stream->_cnt = 0;
    }
}

/* 緩衝に書いた分を書き出す。失敗は EOF。 */
int flush_stream(FILE *stream) {
    int result = 0;
    int pending;
    if ((stream->_flag & (IOREAD | IOWRT)) == IOWRT && big_buffer(stream) &&
        (pending = (int)(stream->_ptr - stream->_base)) > 0) {
        if (write_fd(stream->_file, stream->_base, (unsigned int)pending) == pending) {
            if ((stream->_flag & IORW) != 0) {
                stream->_flag &= ~IOWRT;
            }
        } else {
            stream->_flag |= IOERR;
            result = EOF;
        }
    }
    stream->_ptr = stream->_base;
    stream->_cnt = 0;
    return result;
}

/* 緩衝を読み直し、初めの一文字を返す (msvcrt の _filbuf)。 */
int _filbuf(FILE *stream) {
    if (!in_use(stream) || (stream->_flag & IOSTRG) != 0) {
        return EOF;
    }
    if ((stream->_flag & IOWRT) != 0) {
        stream->_flag |= IOERR;
        return EOF;
    }
    stream->_flag |= IOREAD;
    if (!any_buffer(stream)) {
        get_buffer(stream);
    } else {
        stream->_ptr = stream->_base;
    }
    stream->_cnt = read_fd(stream->_file, stream->_base, (unsigned int)stream->_bufsiz);
    if (stream->_cnt == 0 || stream->_cnt == -1) {
        stream->_flag |= stream->_cnt != 0 ? IOERR : IOEOF;
        stream->_cnt = 0;
        return EOF;
    }
    if ((stream->_flag & (IOWRT | IORW)) == 0 && (fd_flags(stream->_file) & (FTEXT | FEOFLAG)) == (FTEXT | FEOFLAG)) {
        stream->_flag |= IOCTRLZ;
    }
    if (stream->_bufsiz == SMALL_BUFSIZ && (stream->_flag & IOMYBUF) != 0 && (stream->_flag & IOSETVBUF) == 0) {
        stream->_bufsiz = INTERNAL_BUFSIZ;
    }
    stream->_cnt--;
    return 0xFF & *stream->_ptr++;
}

/* 緩衝が一杯のときに一文字を書く (msvcrt の _flsbuf)。 */
int _flsbuf(int c, FILE *stream) {
    int fd = stream->_file;
    int count = 0;
    int written = 0;
    if ((stream->_flag & (IOWRT | IORW)) == 0 || (stream->_flag & IOSTRG) != 0) {
        stream->_flag |= IOERR;
        return EOF;
    }
    if ((stream->_flag & IOREAD) != 0) {
        stream->_cnt = 0;
        if ((stream->_flag & IOEOF) == 0) {
            stream->_flag |= IOERR;
            return EOF;
        }
        stream->_ptr = stream->_base;
        stream->_flag &= ~IOREAD;
    }
    stream->_flag |= IOWRT;
    stream->_flag &= ~IOEOF;
    if (!any_buffer(stream) && !((stream == &_iob[1] || stream == &_iob[2]) && fd_is_device(fd))) {
        get_buffer(stream);
    }
    if (big_buffer(stream)) {
        count = (int)(stream->_ptr - stream->_base);
        stream->_ptr = stream->_base + 1;
        stream->_cnt = stream->_bufsiz - 1;
        if (count > 0) {
            written = write_fd(fd, stream->_base, (unsigned int)count);
        } else if ((fd_flags(fd) & FAPPEND) != 0) {
            lseek_fd(fd, 0, 2);
        }
        *stream->_base = (char)c;
    } else {
        char one = (char)c;
        count = 1;
        written = write_fd(fd, &one, 1);
    }
    if (written != count) {
        stream->_flag |= IOERR;
        return EOF;
    }
    return c & 0xFF;
}

/* stdout と stderr が端末なら、一つの呼び出しの間だけ緩衝を貸す (msvcrt の _stbuf)。 */
int lend_buffer(FILE *stream) {
    int which;
    if (!fd_is_device(stream->_file)) {
        return 0;
    }
    if (stream == &_iob[1]) {
        which = 0;
    } else if (stream == &_iob[2]) {
        which = 1;
    } else {
        return 0;
    }
    if (any_buffer(stream)) {
        return 0;
    }
    if (std_buffers[which] == NULL && (std_buffers[which] = (char *)malloc(INTERNAL_BUFSIZ)) == NULL) {
        return 0;
    }
    stream->_ptr = stream->_base = std_buffers[which];
    stream->_cnt = stream->_bufsiz = INTERNAL_BUFSIZ;
    stream->_flag |= IOWRT | IOYOURBUF | IOFLRTN;
    return 1;
}

/* 貸した緩衝を書き出して返す (msvcrt の _ftbuf)。 */
void return_buffer(int lent, FILE *stream) {
    if (lent && (stream->_flag & IOFLRTN) != 0) {
        flush_stream(stream);
        stream->_flag &= ~(IOYOURBUF | IOFLRTN);
        stream->_bufsiz = 0;
        stream->_base = stream->_ptr = NULL;
    }
}

/* 開き方の文字を読み、低水準の開き方と流れの印にする (msvcrt の _openfile)。読めれば MODE_OK、読めなければ
 * MODE_BAD (EINVAL)、CreateFile の印の文字 (S・R・T・D) があれば MODE_FLAGS。 */
int parse_mode(const char *mode, int *flags, int *stream_flags) {
    int open_flags;
    int flag = _commode;
    int commit_set = 0;
    int going = 1;
    switch (*mode) {
    case 'r':
        open_flags = O_RDONLY;
        flag |= IOREAD;
        break;
    case 'w':
        open_flags = O_WRONLY | O_CREAT | O_TRUNC;
        flag |= IOWRT;
        break;
    case 'a':
        open_flags = O_WRONLY | O_CREAT | O_APPEND;
        flag |= IOWRT;
        break;
    default:
        set_errno(EINVAL);
        return MODE_BAD;
    }
    while (*++mode != 0 && going) {
        switch (*mode) {
        case '+':
            if ((open_flags & O_RDWR) != 0) {
                going = 0;
            } else {
                open_flags = (open_flags | O_RDWR) & ~(O_RDONLY | O_WRONLY);
                flag = (flag | IORW) & ~(IOREAD | IOWRT);
            }
            break;
        case 'b':
        case 't':
            if ((open_flags & (O_TEXT | O_BINARY)) != 0) {
                going = 0;
            } else {
                open_flags |= *mode == 'b' ? O_BINARY : O_TEXT;
            }
            break;
        case 'c':
        case 'n':
            if (commit_set) {
                going = 0;
            } else {
                commit_set = 1;
                flag = *mode == 'c' ? flag | IOCOMMIT : flag & ~IOCOMMIT;
            }
            break;
        case 'S':
        case 'R':
        case 'T':
        case 'D':
            return MODE_FLAGS;
        default:
            going = 0;
            break;
        }
    }
    *flags = open_flags;
    *stream_flags = flag;
    return MODE_OK;
}

/* 書きかけの全ての流れを書き出す。失敗が一つでもあれば EOF。 */
int flush_streams(void) {
    int result = 0;
    int i;
    EnterCriticalSection(&scan_lock);
    for (i = 0; i < STREAM_LIMIT && streams[i] != NULL; i++) {
        FILE *stream = streams[i];
        if (in_use(stream)) {
            lock_stream(stream);
            if (in_use(stream) && flush_stream(stream) == EOF) {
                result = EOF;
            }
            unlock_stream(stream);
        }
    }
    LeaveCriticalSection(&scan_lock);
    return result;
}

void flush_all(void) {
    flush_streams();
}

/* 流れの今の位置 (msvcrt の _ftell)。文字の形では、緩衝の LF を CR LF として数える。 */
long tell_stream(FILE *stream) {
    unsigned int offset;
    long position;
    int fd = stream->_file;
    if (stream->_cnt < 0) {
        stream->_cnt = 0;
    }
    position = lseek_fd(fd, 0, 1);
    if (position < 0) {
        return -1;
    }
    if (!big_buffer(stream)) {
        return position - stream->_cnt;
    }
    offset = (unsigned int)(stream->_ptr - stream->_base);
    if ((stream->_flag & (IOWRT | IOREAD)) != 0) {
        if (fd_is_text(fd)) {
            char *p;
            for (p = stream->_base; p < stream->_ptr; p++) {
                if (*p == '\n') {
                    offset++;
                }
            }
        }
    } else if ((stream->_flag & IORW) == 0) {
        set_errno(EINVAL);
        return -1;
    }
    if (position == 0) {
        return (long)offset;
    }
    if ((stream->_flag & IOREAD) != 0) {
        unsigned int read_count;
        if (stream->_cnt == 0) {
            offset = 0;
            read_count = 0;
        } else {
            read_count = (unsigned int)stream->_cnt + (unsigned int)(stream->_ptr - stream->_base);
            if (fd_is_text(fd)) {
                if (lseek_fd(fd, 0, 2) == position) {
                    char *p;
                    char *end = stream->_base + read_count;
                    for (p = stream->_base; p < end; p++) {
                        if (*p == '\n') {
                            read_count++;
                        }
                    }
                    if ((stream->_flag & IOCTRLZ) != 0) {
                        read_count++;
                    }
                } else {
                    lseek_fd(fd, position, 0);
                    if (read_count <= SMALL_BUFSIZ && (stream->_flag & IOMYBUF) != 0 &&
                        (stream->_flag & IOSETVBUF) == 0) {
                        read_count = SMALL_BUFSIZ;
                    } else {
                        read_count = (unsigned int)stream->_bufsiz;
                    }
                    if ((fd_flags(fd) & FCRLF) != 0) {
                        read_count++;
                    }
                }
            }
        }
        position -= (long)read_count;
    }
    return position + (long)offset;
}
