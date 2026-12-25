#include "internal.h"

/* ---- ファイルの番号 (低水準の入出力) ------------------------------------------------------------- */

/* Windows の msvcrt と同じく、番号ごとに OS のハンドルと印を持つ。番号は空いている最も小さいものを
 * 使う。文字の形 (FTEXT) の読み書きは CR LF と LF を変え、読むときの ^Z をファイルの終わりとする。 */

#define FD_LIMIT 2048

#define LF 10
#define CR 13
#define CTRLZ 26

#define FILE_TYPE_UNKNOWN 0u
#define FILE_TYPE_CHAR 2u
#define FILE_TYPE_PIPE 3u
#define STD_INPUT_HANDLE ((DWORD)-10)

#define ERROR_ACCESS_DENIED 5u
#define ERROR_BROKEN_PIPE 109u

#define CREATE_NEW 1u
#define OPEN_ALWAYS 4u
#define TRUNCATE_EXISTING 5u
#define FILE_ATTRIBUTE_NORMAL 0x80u
#define FILE_ATTRIBUTE_TEMPORARY 0x100u
#define FILE_FLAG_DELETE_ON_CLOSE 0x04000000u
#define FILE_FLAG_SEQUENTIAL_SCAN 0x08000000u
#define FILE_FLAG_RANDOM_ACCESS 0x10000000u
#define DELETE_ACCESS 0x00010000u
#define FILE_SHARE_DELETE 4u

IMPORT BOOL WINAPI SetFilePointerEx(HANDLE file, long long distance, long long *position, DWORD origin);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);
IMPORT BOOL WINAPI FlushFileBuffers(HANDLE file);

typedef struct {
    HANDLE handle;
    unsigned char flags;
    unsigned char pipe_char;
} FdInfo;

static FdInfo fds[FD_LIMIT];
static CRITICAL_SECTION fd_lock;

/* OS のエラーを errno に移す (msvcrt の _dosmaperr の表)。 */
static const struct {
    DWORD os;
    unsigned char error;
} error_map[] = {
    {1, EINVAL},   {2, ENOENT},   {3, ENOENT},   {4, EMFILE},   {5, EACCES},   {6, EBADF},
    {7, ENOMEM},   {8, ENOMEM},   {9, ENOMEM},   {10, E2BIG},   {11, ENOEXEC}, {12, EINVAL},
    {13, EINVAL},  {15, ENOENT},  {16, EACCES},  {17, EXDEV},   {18, ENOENT},  {33, EACCES},
    {53, ENOENT},  {65, EACCES},  {67, ENOENT},  {80, EEXIST},  {82, EACCES},  {83, EACCES},
    {87, EINVAL},  {89, EAGAIN},  {108, EACCES}, {109, EPIPE},  {112, ENOSPC}, {114, EBADF},
    {128, ECHILD}, {129, ECHILD}, {130, EBADF},  {131, EINVAL}, {132, EACCES}, {145, ENOTEMPTY},
    {158, EACCES}, {161, ENOENT}, {164, EAGAIN}, {167, EACCES}, {183, EEXIST}, {206, ENOENT},
    {215, EAGAIN}, {1816, ENOMEM},
};

void map_os_error(DWORD os) {
    size_t i;
    thread_data()->os_error = os;
    for (i = 0; i < sizeof(error_map) / sizeof(error_map[0]); i++) {
        if (error_map[i].os == os) {
            set_errno(error_map[i].error);
            return;
        }
    }
    if (os >= 19 && os <= 36) {
        set_errno(EACCES);
    } else if (os >= 188 && os <= 202) {
        set_errno(ENOEXEC);
    } else {
        set_errno(EINVAL);
    }
}

/* 読み書きの失敗。開き方が許さない読み書き (ERROR_ACCESS_DENIED) は EBADF にする。 */
static void transfer_error(DWORD os) {
    map_os_error(os);
    if (os == ERROR_ACCESS_DENIED) {
        set_errno(EBADF);
    }
}

static void bad_fd(void) {
    thread_data()->os_error = 0;
    refuse(EBADF);
}

int fd_valid(int fd) {
    return fd >= 0 && fd < FD_LIMIT && (fds[fd].flags & FOPEN) != 0;
}

int fd_is_text(int fd) {
    return fd_valid(fd) && (fds[fd].flags & FTEXT) != 0;
}

int fd_is_device(int fd) {
    return fd_valid(fd) && (fds[fd].flags & FDEV) != 0;
}

int fd_flags(int fd) {
    return fd_valid(fd) ? fds[fd].flags : 0;
}

/* 標準の三つの番号を、プロセスの標準ハンドルから作る。 */
static void lowio_start(void) {
    static const DWORD which[3] = {STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE};
    int fd;
    InitializeCriticalSection(&fd_lock);
    for (fd = 0; fd < FD_LIMIT; fd++) {
        fds[fd].handle = INVALID_HANDLE_VALUE;
        fds[fd].pipe_char = LF;
    }
    for (fd = 0; fd < 3; fd++) {
        HANDLE handle = GetStdHandle(which[fd]);
        DWORD type;
        fds[fd].flags = FOPEN | FTEXT;
        if (handle == INVALID_HANDLE_VALUE || handle == NULL) {
            fds[fd].flags |= FDEV;
            continue;
        }
        type = GetFileType(handle);
        if (type == FILE_TYPE_UNKNOWN) {
            fds[fd].flags |= FDEV;
            continue;
        }
        fds[fd].handle = handle;
        if ((type & 0xFFu) == FILE_TYPE_CHAR) {
            fds[fd].flags |= FDEV;
        } else if ((type & 0xFFu) == FILE_TYPE_PIPE) {
            fds[fd].flags |= FPIPE;
        }
    }
}

/* 空いている最も小さい番号を取る。無ければ -1 と EMFILE。 */
static int fd_take(void) {
    int fd;
    EnterCriticalSection(&fd_lock);
    for (fd = 0; fd < FD_LIMIT; fd++) {
        if ((fds[fd].flags & FOPEN) == 0) {
            fds[fd].flags = FOPEN;
            fds[fd].handle = INVALID_HANDLE_VALUE;
            fds[fd].pipe_char = LF;
            LeaveCriticalSection(&fd_lock);
            return fd;
        }
    }
    LeaveCriticalSection(&fd_lock);
    set_errno(EMFILE);
    thread_data()->os_error = 0;
    return -1;
}

static void fd_release(int fd) {
    EnterCriticalSection(&fd_lock);
    fds[fd].flags = 0;
    fds[fd].handle = INVALID_HANDLE_VALUE;
    LeaveCriticalSection(&fd_lock);
}

/* コンソールのアプリケーションは標準の番号を変えると標準ハンドルも変える (SetStdHandle)。 */
int std_handle_changes(int fd) {
    return fd <= 2 && app_type == 1;
}

long lseek_fd(int fd, long offset, int origin) {
    long long position;
    if (!fd_valid(fd)) {
        bad_fd();
        return -1;
    }
    if (!SetFilePointerEx(fds[fd].handle, offset, &position, (DWORD)origin)) {
        map_os_error(GetLastError());
        return -1;
    }
    fds[fd].flags &= (unsigned char)~FEOFLAG;
    return (long)position;
}

/* 文字の形なら CR LF を LF にし、^Z で終わる (msvcrt の _read)。 */
int read_fd(int fd, void *buffer, unsigned int count) {
    char *out = (char *)buffer;
    char *p;
    char *q;
    DWORD got = 0;
    int total = 0;
    FdInfo *info;
    if (!fd_valid(fd)) {
        bad_fd();
        return -1;
    }
    info = &fds[fd];
    if (count == 0 || (info->flags & FEOFLAG) != 0) {
        return 0;
    }
    if ((info->flags & (FPIPE | FDEV)) != 0 && info->pipe_char != LF) {
        *out++ = (char)info->pipe_char;
        total++;
        count--;
        info->pipe_char = LF;
    }
    if (!ReadFile(info->handle, out, count, &got, NULL)) {
        DWORD os = GetLastError();
        if (os == ERROR_BROKEN_PIPE) {
            return 0;
        }
        transfer_error(os);
        return -1;
    }
    total += (int)got;
    if ((info->flags & FTEXT) == 0) {
        return total;
    }
    out = (char *)buffer;
    if (total != 0 && out[0] == LF) {
        info->flags |= FCRLF;
    } else {
        info->flags &= (unsigned char)~FCRLF;
    }
    p = q = out;
    while (p < out + total) {
        if (*p == CTRLZ) {
            if ((info->flags & FDEV) == 0) {
                info->flags |= FEOFLAG;
            }
            break;
        }
        if (*p != CR) {
            *q++ = *p++;
        } else if (p < out + total - 1) {
            if (p[1] == LF) {
                p += 2;
                *q++ = LF;
            } else {
                *q++ = *p++;
            }
        } else {
            char peek = 0;
            DWORD peeked = 0;
            ++p;
            if (!ReadFile(info->handle, &peek, 1, &peeked, NULL) || peeked == 0) {
                *q++ = CR;
            } else if ((info->flags & (FDEV | FPIPE)) != 0) {
                if (peek == LF) {
                    *q++ = LF;
                } else {
                    *q++ = CR;
                    info->pipe_char = (unsigned char)peek;
                }
            } else if (q == out && peek == LF) {
                *q++ = LF;
            } else {
                lseek_fd(fd, -1, 1);
                if (peek != LF) {
                    *q++ = CR;
                }
            }
        }
    }
    return (int)(q - out);
}

/* 通常のファイルの番号を直接読む。流れの緩衝を通さず、いつもの低水準の読み出しを使う。 */
int _read(int fd, void *buffer, unsigned int count) {
    if (!fd_valid(fd)) {
        bad_fd();
        return -1;
    }
    if (count > INT_MAX || (buffer == NULL && count != 0 && (fds[fd].flags & FEOFLAG) == 0)) {
        thread_data()->os_error = 0;
        invalid_parameter();
        return -1;
    }
    if (fd < 3 || (fd_flags(fd) & (FDEV | FPIPE)) != 0) {
        CrtUnsupported("_read", "通常のファイル以外の番号");
        return -1;
    }
    return read_fd(fd, buffer, count);
}

/* 文字の形なら LF を CR LF にして書き、元の文字の数を返す (msvcrt の _write)。 */
int write_fd(int fd, const void *buffer, unsigned int count) {
    const char *data = (const char *)buffer;
    DWORD os = 0;
    DWORD written = 0;
    unsigned int done = 0;
    unsigned int lf_count = 0;
    FdInfo *info;
    if (!fd_valid(fd)) {
        bad_fd();
        return -1;
    }
    info = &fds[fd];
    if (count == 0) {
        return 0;
    }
    if ((info->flags & FAPPEND) != 0) {
        lseek_fd(fd, 0, 2);
    }
    if ((info->flags & FTEXT) != 0) {
        char lf_buffer[1025];
        const char *p = data;
        while ((unsigned int)(p - data) < count) {
            char *q = lf_buffer;
            while (q - lf_buffer < (int)sizeof(lf_buffer) - 1 && (unsigned int)(p - data) < count) {
                char c = *p++;
                if (c == LF) {
                    ++lf_count;
                    *q++ = CR;
                }
                *q++ = c;
            }
            if (WriteFile(info->handle, lf_buffer, (DWORD)(q - lf_buffer), &written, NULL)) {
                done += written;
                if (written < (DWORD)(q - lf_buffer)) {
                    break;
                }
            } else {
                os = GetLastError();
                break;
            }
        }
    } else if (WriteFile(info->handle, data, count, &written, NULL)) {
        done = written;
    } else {
        os = GetLastError();
    }
    if (done == 0) {
        if (os != 0) {
            transfer_error(os);
            return -1;
        }
        if ((info->flags & FDEV) != 0 && *data == CTRLZ) {
            return 0;
        }
        set_errno(ENOSPC);
        thread_data()->os_error = 0;
        return -1;
    }
    return (int)(done - lf_count);
}

/* shflag の指定が他の口へ許すこと。SH_SECURE は、読むだけで開く時に限り読みを許す。知らない値は -1。 */
static int shared_access(int sharing, DWORD access, DWORD *share) {
    switch (sharing) {
    case SH_DENYRW:
        *share = 0;
        return 0;
    case SH_DENYWR:
        *share = FILE_SHARE_READ;
        return 0;
    case SH_DENYRD:
        *share = FILE_SHARE_WRITE;
        return 0;
    case SH_DENYNO:
        *share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        return 0;
    case SH_SECURE:
        *share = access == GENERIC_READ ? FILE_SHARE_READ : 0;
        return 0;
    default:
        return -1;
    }
}

/* ファイルを開いて番号を返す (msvcrt の _sopen)。失敗は -1、扱わない使い方は OPEN_STD_SWAP。 */
int open_fd(FileName name, int flags, int sharing) {
    DWORD access;
    DWORD disposition;
    DWORD share;
    DWORD attributes = FILE_ATTRIBUTE_NORMAL;
    DWORD type;
    HANDLE handle;
    unsigned char fd_flags_new = 0;
    int fd;
    int text = (flags & O_BINARY) == 0 && ((flags & O_TEXT) != 0 || _fmode != O_BINARY);
    access = (flags & O_RDWR) != 0 ? GENERIC_READ | GENERIC_WRITE : (flags & O_WRONLY) != 0 ? GENERIC_WRITE : GENERIC_READ;
    switch (flags & (O_CREAT | O_EXCL | O_TRUNC)) {
    case 0:
    case O_EXCL:
        disposition = OPEN_EXISTING;
        break;
    case O_CREAT:
        disposition = OPEN_ALWAYS;
        break;
    case O_CREAT | O_EXCL:
    case O_CREAT | O_TRUNC | O_EXCL:
        disposition = CREATE_NEW;
        break;
    case O_TRUNC:
    case O_TRUNC | O_EXCL:
        disposition = TRUNCATE_EXISTING;
        break;
    default:
        disposition = CREATE_ALWAYS;
        break;
    }
    if (shared_access(sharing, access, &share) != 0) {
        refuse(EINVAL);
        return -1;
    }
    if ((flags & O_TEMPORARY) != 0) {
        attributes |= FILE_FLAG_DELETE_ON_CLOSE;
        access |= DELETE_ACCESS;
        share |= FILE_SHARE_DELETE;
    }
    if ((flags & O_SHORT_LIVED) != 0) {
        attributes |= FILE_ATTRIBUTE_TEMPORARY;
    }
    if ((flags & O_SEQUENTIAL) != 0) {
        attributes |= FILE_FLAG_SEQUENTIAL_SCAN;
    } else if ((flags & O_RANDOM) != 0) {
        attributes |= FILE_FLAG_RANDOM_ACCESS;
    }
    fd = fd_take();
    if (fd < 0) {
        return -1;
    }
    if (std_handle_changes(fd)) {
        fd_release(fd);
        return OPEN_STD_SWAP;
    }
    handle = name.units != NULL ? CreateFileW(name.units, access, share, NULL, disposition, attributes, NULL)
                                : CreateFileA(name.bytes, access, share, NULL, disposition, attributes, NULL);
    if (handle == INVALID_HANDLE_VALUE) {
        fd_release(fd);
        map_os_error(GetLastError());
        return -1;
    }
    type = GetFileType(handle);
    if (type == FILE_TYPE_UNKNOWN) {
        DWORD os = GetLastError();
        CloseHandle(handle);
        fd_release(fd);
        map_os_error(os);
        return -1;
    }
    if (type == FILE_TYPE_CHAR) {
        fd_flags_new |= FDEV;
    } else if (type == FILE_TYPE_PIPE) {
        fd_flags_new |= FPIPE;
    }
    fds[fd].handle = handle;
    fds[fd].flags = (unsigned char)(FOPEN | fd_flags_new | ((flags & O_APPEND) != 0 ? FAPPEND : 0));
    if (text) {
        fds[fd].flags |= FTEXT;
        if ((fd_flags_new & (FDEV | FPIPE)) == 0 && (flags & O_RDWR) != 0) {
            /* 読み書きの文字の形で開いたファイルが ^Z で終わるなら、msvcrt はその ^Z を切り落とす。 */
            long last = lseek_fd(fd, -1, 2);
            if (last != -1) {
                char c = 0;
                if (read_fd(fd, &c, 1) == 0 && c == CTRLZ) {
                    SetFilePointerEx(handle, last, NULL, 0);
                    SetEndOfFile(handle);
                }
                lseek_fd(fd, 0, 0);
            }
        }
    }
    return fd;
}

/* 番号のファイルの書き出しを OS に確かめる (msvcrt の _commit)。失敗は EBADF と -1。 */
int commit_fd(int fd) {
    if (!fd_valid(fd)) {
        bad_fd();
        return -1;
    }
    if (!FlushFileBuffers(fds[fd].handle)) {
        thread_data()->os_error = GetLastError();
        set_errno(EBADF);
        return -1;
    }
    return 0;
}

/* 番号を閉じる。失敗は -1。標準の番号を変える使い方は呼ぶ側が先に std_handle_changes で除く。 */
int close_fd(int fd) {
    HANDLE handle;
    DWORD os = 0;
    if (!fd_valid(fd)) {
        bad_fd();
        return -1;
    }
    handle = fds[fd].handle;
    if (handle != INVALID_HANDLE_VALUE &&
        !(((fd == 1 && fd_valid(2)) || (fd == 2 && fd_valid(1))) && fds[1].handle == fds[2].handle) &&
        !CloseHandle(handle)) {
        os = GetLastError();
    }
    fd_release(fd);
    if (os != 0) {
        map_os_error(os);
        return -1;
    }
    return 0;
}

/* 番号の形を変え、前の形を返す。 */
int _setmode(int fd, int mode) {
    int old;
    if (!fd_valid(fd)) {
        bad_fd();
        return -1;
    }
    old = (fds[fd].flags & FTEXT) != 0 ? O_TEXT : O_BINARY;
    if (mode == O_BINARY) {
        fds[fd].flags &= (unsigned char)~FTEXT;
    } else if (mode == O_TEXT) {
        fds[fd].flags |= FTEXT;
    } else {
        invalid_parameter();
        return -1;
    }
    return old;
}

/* 番号が文字の装置 (コンソールなど) なら 0 でない。開いていない番号は 0 と EBADF。 */
int _isatty(int fd) {
    if (!fd_valid(fd)) {
        bad_fd();
        return 0;
    }
    return fd_is_device(fd) ? FDEV : 0;
}

/* 番号の OS のハンドル。開いていない番号は -1 と EBADF。 */
intptr_t _get_osfhandle(int fd) {
    if (!fd_valid(fd) || fds[fd].handle == INVALID_HANDLE_VALUE) {
        bad_fd();
        return -1;
    }
    return (intptr_t)fds[fd].handle;
}
