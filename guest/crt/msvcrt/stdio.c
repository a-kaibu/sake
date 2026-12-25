#include "internal.h"

/* ---- 流れの関数 (fopen・fread・fwrite・fgetc ほか) ------------------------------------------------ */

/* どの関数も Windows の msvcrt と同じく流れに錠をかけてから扱う。 */

/* 開いた番号を流れに結ぶ。開けなければ NULL、扱わない使い方なら *unsupported に理由の番号。 */
#define STOP_NONE 0
#define STOP_CODED 1
#define STOP_STD 2

static FILE *open_stream(FileName name, const char *mode, int sharing, FILE *stream, int *unsupported) {
    int flags;
    int stream_flags;
    int fd;
    int parsed = parse_mode(mode, &flags, &stream_flags);
    *unsupported = STOP_NONE;
    if (parsed == MODE_BAD) {
        return NULL;
    }
    fd = open_fd(name, flags, sharing);
    if (fd < 0) {
        *unsupported = fd == OPEN_STD_SWAP ? STOP_STD : STOP_NONE;
        return NULL;
    }
    if (parsed == MODE_CODED) {
        *unsupported = STOP_CODED;
        return NULL;
    }
    stream->_flag = stream_flags;
    stream->_cnt = 0;
    stream->_tmpfname = stream->_base = stream->_ptr = NULL;
    stream->_file = fd;
    return stream;
}

/* fopen・_fsopen・_wfsopen の共通の形。誤りを見る順は Windows の msvcrt と同じ: 名前の NULL (知らせは出さない)、mode の
 * NULL と空、空の名前 (知らせは出さない)。 */
static FILE *share_open(const char *function, FileName name, const char *mode, int sharing) {
    FILE *stream;
    FILE *result;
    int unsupported;
    if (name.bytes == NULL && name.units == NULL) {
        set_errno(EINVAL);
        return NULL;
    }
    if (mode == NULL || *mode == 0) {
        invalid_parameter();
        return NULL;
    }
    if (name.units != NULL ? *name.units == 0 : *name.bytes == 0) {
        set_errno(EINVAL);
        return NULL;
    }
    stream = take_stream();
    if (stream == NULL) {
        set_errno(EMFILE);
        return NULL;
    }
    result = open_stream(name, mode, sharing, stream, &unsupported);
    unlock_stream(stream);
    if (unsupported == STOP_CODED) {
        CrtUnsupported(function, "開き方の ccs (文字の符号化)");
    } else if (unsupported == STOP_STD) {
        CrtUnsupported(function, "コンソールのアプリケーションの標準の番号の差し替え");
    }
    return result;
}

FILE *_fsopen(const char *name, const char *mode, int sharing) {
    FileName file = {name, NULL};
    return share_open("_fsopen", file, mode, sharing);
}

FILE *fopen(const char *name, const char *mode) {
    FileName file = {name, NULL};
    return share_open("fopen", file, mode, SH_DENYNO);
}

/* 開き方の字はどれも ASCII なので、他の単位は開き方にならない字 (DEL) にして写す。 */
FILE *_wfsopen(const WCHAR *name, const WCHAR *mode, int sharing) {
    FileName file = {NULL, name};
    char *letters = NULL;
    FILE *result;
    if (name != NULL && mode != NULL) {
        size_t length = wcslen(mode);
        size_t at;
        letters = malloc(length + 1);
        if (letters == NULL) {
            set_errno(ENOMEM);
            return NULL;
        }
        for (at = 0; at <= length; at++) {
            letters[at] = mode[at] < 0x7F ? (char)mode[at] : 0x7F;
        }
    }
    result = share_open("_wfsopen", file, letters, sharing);
    free(letters);
    return result;
}

/* 流れを閉じる。番号を閉じられない使い方なら CLOSE_STD_SWAP (何も変えない)。 */
static int close_stream(FILE *stream) {
    int result = EOF;
    if ((stream->_flag & IOSTRG) != 0) {
        stream->_flag = 0;
        return EOF;
    }
    if (in_use(stream)) {
        int closed;
        if (std_handle_changes(stream->_file)) {
            return CLOSE_STD_SWAP;
        }
        result = flush_stream(stream);
        free_buffer(stream);
        closed = close_fd(stream->_file);
        if (closed < 0) {
            result = EOF;
        }
    }
    stream->_flag = 0;
    return result;
}

int fclose(FILE *stream) {
    int result;
    if (stream == NULL) {
        invalid_parameter();
        return EOF;
    }
    lock_stream(stream);
    result = close_stream(stream);
    unlock_stream(stream);
    if (result == CLOSE_STD_SWAP) {
        CrtUnsupported("fclose", "コンソールのアプリケーションの標準の番号の差し替え");
    }
    return result;
}

FILE *freopen(const char *name, const char *mode, FILE *stream) {
    FILE *result = NULL;
    int unsupported = STOP_NONE;
    if (name == NULL || mode == NULL || stream == NULL) {
        invalid_parameter();
        return NULL;
    }
    lock_stream(stream);
    if (in_use(stream) && close_stream(stream) == CLOSE_STD_SWAP) {
        unsupported = STOP_STD;
    } else {
        stream->_ptr = stream->_base = NULL;
        stream->_cnt = stream->_flag = 0;
        FileName file = {name, NULL};
        result = open_stream(file, mode, SH_DENYNO, stream, &unsupported);
    }
    unlock_stream(stream);
    if (unsupported == STOP_CODED) {
        CrtUnsupported("freopen", "開き方の ccs (文字の符号化)");
    } else if (unsupported == STOP_STD) {
        CrtUnsupported("freopen", "コンソールのアプリケーションの標準の番号の差し替え");
    }
    return result;
}

FILE *_fdopen(int fd, const char *mode) {
    int flags;
    int stream_flags;
    FILE *stream;
    if (mode == NULL) {
        invalid_parameter();
        return NULL;
    }
    if (!fd_valid(fd)) {
        refuse(EBADF);
        return NULL;
    }
    switch (parse_mode(mode, &flags, &stream_flags)) {
    case MODE_OK:
        break;
    case MODE_CODED:
        CrtUnsupported("_fdopen", "開き方の ccs (文字の符号化)");
        return NULL;
    default:
        return NULL;
    }
    stream = take_stream();
    if (stream == NULL) {
        set_errno(EMFILE);
        return NULL;
    }
    stream->_flag = stream_flags;
    stream->_file = fd;
    unlock_stream(stream);
    return stream;
}

int _fileno(FILE *stream) {
    if (stream == NULL) {
        invalid_parameter();
        return -1;
    }
    return stream->_file;
}

int ferror(FILE *stream) {
    if (stream == NULL) {
        invalid_parameter();
        return 0;
    }
    return stream->_flag & IOERR;
}

int feof(FILE *stream) {
    if (stream == NULL) {
        invalid_parameter();
        return 0;
    }
    return stream->_flag & IOEOF;
}

static int get_char(FILE *stream) {
    return --stream->_cnt >= 0 ? 0xFF & *stream->_ptr++ : _filbuf(stream);
}

static int put_char(int c, FILE *stream) {
    return --stream->_cnt >= 0 ? 0xFF & (*stream->_ptr++ = (char)c) : _flsbuf(c, stream);
}

int fgetc(FILE *stream) {
    int c;
    if (stream == NULL) {
        invalid_parameter();
        return EOF;
    }
    lock_stream(stream);
    c = get_char(stream);
    unlock_stream(stream);
    return c;
}

int getchar(void) {
    return fgetc(&_iob[0]);
}

int getc(FILE *stream) {
    return fgetc(stream);
}

int fputc(int c, FILE *stream) {
    int result;
    if (stream == NULL) {
        invalid_parameter();
        return EOF;
    }
    lock_stream(stream);
    result = put_char(c, stream);
    unlock_stream(stream);
    return result;
}

int putc(int c, FILE *stream) {
    return fputc(c, stream);
}

int putchar(int c) {
    return fputc(c, &_iob[1]);
}

int ungetc(int c, FILE *stream) {
    int result = EOF;
    if (stream == NULL) {
        invalid_parameter();
        return EOF;
    }
    if (c == EOF) {
        return EOF;
    }
    lock_stream(stream);
    if ((stream->_flag & IOREAD) != 0 || ((stream->_flag & IORW) != 0 && (stream->_flag & IOWRT) == 0)) {
        if (stream->_base == NULL) {
            get_buffer(stream);
        }
        if (stream->_ptr == stream->_base) {
            if (stream->_cnt != 0) {
                unlock_stream(stream);
                return EOF;
            }
            stream->_ptr++;
        }
        if ((stream->_flag & IOSTRG) != 0) {
            if (*--stream->_ptr != (char)c) {
                ++stream->_ptr;
                unlock_stream(stream);
                return EOF;
            }
        } else {
            *--stream->_ptr = (char)c;
        }
        stream->_cnt++;
        stream->_flag &= ~IOEOF;
        stream->_flag |= IOREAD;
        result = c & 0xFF;
    }
    unlock_stream(stream);
    return result;
}

char *fgets(char *text, int count, FILE *stream) {
    char *p = text;
    char *result = text;
    if ((text == NULL && count != 0) || count < 0 || stream == NULL) {
        invalid_parameter();
        return NULL;
    }
    if (count == 0) {
        return NULL;
    }
    lock_stream(stream);
    while (--count) {
        int c = get_char(stream);
        if (c == EOF) {
            if (p == text) {
                result = NULL;
            }
            break;
        }
        if ((*p++ = (char)c) == '\n') {
            break;
        }
    }
    if (result != NULL) {
        *p = 0;
    }
    unlock_stream(stream);
    return result;
}

/* 緩衝を通さずに一度に運ぶ長さ: count のうち緩衝の倍数 (緩衝が無ければ全て)。一度の読み書きは 32 ビットの長さまで。 */
static unsigned int whole_buffers(size_t count, unsigned int buffer_size) {
    unsigned int most = count > INT_MAX ? INT_MAX : (unsigned int)count;
    return buffer_size != 0 ? most - most % buffer_size : most;
}

/* msvcrt の _fread_lk: 緩衝にある分を写し、大きな残りは緩衝を通さずに読む。 */
static size_t read_locked(void *buffer, size_t size, size_t num, FILE *stream) {
    char *data = (char *)buffer;
    size_t total = size * num;
    size_t count = total;
    unsigned int buffer_size = any_buffer(stream) ? (unsigned int)stream->_bufsiz : INTERNAL_BUFSIZ;
    if (count == 0) {
        return 0;
    }
    while (count != 0) {
        if (any_buffer(stream) && stream->_cnt != 0) {
            unsigned int n = count < (unsigned int)stream->_cnt ? (unsigned int)count : (unsigned int)stream->_cnt;
            memcpy(data, stream->_ptr, n);
            count -= n;
            stream->_cnt -= (int)n;
            stream->_ptr += n;
            data += n;
        } else if (count >= buffer_size) {
            unsigned int n = whole_buffers(count, buffer_size);
            int got = read_fd(stream->_file, data, n);
            if (got == 0) {
                stream->_flag |= IOEOF;
                return (total - count) / size;
            }
            if (got == -1) {
                stream->_flag |= IOERR;
                return (total - count) / size;
            }
            count -= (unsigned int)got;
            data += got;
        } else {
            int c = _filbuf(stream);
            if (c == EOF) {
                return (total - count) / size;
            }
            *data++ = (char)c;
            --count;
            buffer_size = (unsigned int)stream->_bufsiz;
        }
    }
    return num;
}

size_t fread(void *buffer, size_t size, size_t num, FILE *stream) {
    size_t result;
    if (size == 0 || num == 0) {
        return 0;
    }
    if (buffer == NULL || stream == NULL || num > (size_t)-1 / size) {
        invalid_parameter();
        return 0;
    }
    lock_stream(stream);
    result = read_locked(buffer, size, num, stream);
    unlock_stream(stream);
    return result;
}

/* msvcrt の _fwrite_lk: 緩衝の空きに写し、大きな残りは緩衝を通さずに書く。 */
static size_t write_locked(const void *buffer, size_t size, size_t num, FILE *stream) {
    const char *data = (const char *)buffer;
    size_t total = size * num;
    size_t count = total;
    unsigned int buffer_size = any_buffer(stream) ? (unsigned int)stream->_bufsiz : INTERNAL_BUFSIZ;
    if (count == 0) {
        return 0;
    }
    while (count != 0) {
        if (big_buffer(stream) && stream->_cnt != 0) {
            unsigned int n = count < (unsigned int)stream->_cnt ? (unsigned int)count : (unsigned int)stream->_cnt;
            memcpy(stream->_ptr, data, n);
            count -= n;
            stream->_cnt -= (int)n;
            stream->_ptr += n;
            data += n;
        } else if (count >= buffer_size) {
            unsigned int n;
            int wrote;
            if (big_buffer(stream) && flush_stream(stream) != 0) {
                return (total - count) / size;
            }
            n = whole_buffers(count, buffer_size);
            wrote = write_fd(stream->_file, data, n);
            if (wrote == -1) {
                stream->_flag |= IOERR;
                return (total - count) / size;
            }
            count -= (unsigned int)wrote > n ? n : (unsigned int)wrote;
            data += (unsigned int)wrote > n ? n : (unsigned int)wrote;
            if ((unsigned int)wrote < n) {
                stream->_flag |= IOERR;
                return (total - count) / size;
            }
        } else {
            if (_flsbuf((unsigned char)*data, stream) == EOF) {
                return (total - count) / size;
            }
            ++data;
            --count;
            buffer_size = stream->_bufsiz > 0 ? (unsigned int)stream->_bufsiz : 1;
        }
    }
    return num;
}

size_t fwrite(const void *buffer, size_t size, size_t num, FILE *stream) {
    size_t result;
    if (size == 0 || num == 0) {
        return 0;
    }
    if (buffer == NULL || stream == NULL || num > (size_t)-1 / size) {
        invalid_parameter();
        return 0;
    }
    lock_stream(stream);
    result = write_locked(buffer, size, num, stream);
    unlock_stream(stream);
    return result;
}

int fputs(const char *text, FILE *stream) {
    size_t length;
    size_t done;
    int lent;
    if (text == NULL || stream == NULL) {
        invalid_parameter();
        return EOF;
    }
    length = strlen(text);
    lock_stream(stream);
    lent = lend_buffer(stream);
    done = write_locked(text, 1, length, stream);
    return_buffer(lent, stream);
    unlock_stream(stream);
    return done == length ? 0 : EOF;
}

/* 文と改行を、標準出力への一回の書き込みにまとめる。 */
int puts(const char *text) {
    FILE *stream = &_iob[1];
    size_t length;
    size_t done;
    int lent;
    if (text == NULL) {
        invalid_parameter();
        return EOF;
    }
    length = strlen(text);
    lock_stream(stream);
    lent = lend_buffer(stream);
    done = write_locked(text, 1, length, stream);
    if (done == length && put_char('\n', stream) == EOF) {
        done = 0;
        length = 1;
    }
    return_buffer(lent, stream);
    unlock_stream(stream);
    return done == length ? 0 : EOF;
}

int fflush(FILE *stream) {
    int result;
    if (stream == NULL) {
        return flush_streams();
    }
    lock_stream(stream);
    result = flush_stream(stream);
    if (result == 0 && (stream->_flag & IOCOMMIT) != 0 && commit_fd(stream->_file) != 0) {
        result = EOF;
    }
    unlock_stream(stream);
    return result;
}

int fseek(FILE *stream, long offset, int origin) {
    int result;
    if (stream == NULL || origin < 0 || origin > 2) {
        invalid_parameter();
        return -1;
    }
    lock_stream(stream);
    if (!in_use(stream)) {
        set_errno(EINVAL);
        unlock_stream(stream);
        return -1;
    }
    stream->_flag &= ~IOEOF;
    if (origin == 1) {
        offset += tell_stream(stream);
        origin = 0;
    }
    flush_stream(stream);
    if ((stream->_flag & IORW) != 0) {
        stream->_flag &= ~(IOWRT | IOREAD);
    } else if ((stream->_flag & IOREAD) != 0 && (stream->_flag & IOMYBUF) != 0 &&
               (stream->_flag & IOSETVBUF) == 0) {
        stream->_bufsiz = SMALL_BUFSIZ;
    }
    result = lseek_fd(stream->_file, offset, origin) == -1 ? -1 : 0;
    unlock_stream(stream);
    return result;
}

/* 初めの位置へ戻し、終わりと誤りの印を消す。 */
void rewind(FILE *stream) {
    if (stream == NULL) {
        invalid_parameter();
        return;
    }
    lock_stream(stream);
    fseek(stream, 0, 0);
    stream->_flag &= ~(IOEOF | IOERR);
    unlock_stream(stream);
}

long ftell(FILE *stream) {
    long result;
    if (stream == NULL) {
        invalid_parameter();
        return -1;
    }
    lock_stream(stream);
    result = tell_stream(stream);
    unlock_stream(stream);
    return result;
}

#define IOFBF 0x0000
#define IOLBF 0x0040

int setvbuf(FILE *stream, char *buffer, int type, size_t size) {
    if (stream == NULL || (type != IONBF && (size < 2 || size > INT_MAX || (type != IOFBF && type != IOLBF)))) {
        invalid_parameter();
        return -1;
    }
    size &= ~(size_t)1;
    lock_stream(stream);
    flush_stream(stream);
    free_buffer(stream);
    stream->_flag &= ~(IOMYBUF | IOYOURBUF | IONBF | IOSETVBUF | IOFLRTN | IOCTRLZ | IOFEOF);
    if ((type & IONBF) != 0) {
        stream->_flag |= IONBF;
        buffer = (char *)&stream->_charbuf;
        size = 2;
    } else if (buffer == NULL) {
        buffer = (char *)malloc(size);
        if (buffer == NULL) {
            unlock_stream(stream);
            return -1;
        }
        stream->_flag |= IOMYBUF | IOSETVBUF;
    } else {
        stream->_flag |= IOYOURBUF | IOSETVBUF;
    }
    stream->_bufsiz = (int)size;
    stream->_ptr = stream->_base = buffer;
    stream->_cnt = 0;
    unlock_stream(stream);
    return 0;
}

void setbuf(FILE *stream, char *buffer) {
    if (buffer == NULL) {
        setvbuf(stream, NULL, IONBF, 0);
    } else {
        setvbuf(stream, buffer, IOFBF, 512);
    }
}
