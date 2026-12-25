#include "internal.h"

/* ---- 流れの緩衝の読み直しと書き出し (_filbuf・_flsbuf) ------------------------------------------ */

static int any_buffer(const FILE *stream) {
    return (stream->_flag & (IOMYBUF | IONBF | IOYOURBUF)) != 0;
}

static int big_buffer(const FILE *stream) {
    return (stream->_flag & (IOMYBUF | IOYOURBUF)) != 0;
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

/* 緩衝を読み直し、初めの width バイト (1 か 2) の値を返す (msvcrt の _filbuf と _filwbuf)。2 バイトの読みで 1 バイトしか
 * 残っていなければ、エラーの印を立てて捨てる (Windows 実機)。 */
int fill_units(FILE *stream, int width) {
    int value = 0;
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
    if (stream->_cnt < width) {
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
    stream->_cnt -= width;
    memcpy(&value, stream->_ptr, (size_t)width);
    stream->_ptr += width;
    return value;
}

int _filbuf(FILE *stream) {
    return fill_units(stream, 1);
}

/* 緩衝が一杯のときに width バイト (1 か 2) の値を書く (msvcrt の _flsbuf と _flswbuf)。 */
int flush_units(int c, FILE *stream, int width) {
    int fd = stream->_file;
    int count = 0;
    int written = 0;
    if ((stream->_flag & (IOWRT | IORW)) == 0 || (stream->_flag & IOSTRG) != 0) {
        set_errno((stream->_flag & (IOWRT | IORW)) == 0 ? EBADF : ERANGE);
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
        stream->_ptr = stream->_base + width;
        stream->_cnt = stream->_bufsiz - width;
        if (count > 0) {
            written = write_fd(fd, stream->_base, (unsigned int)count);
        } else if ((fd_flags(fd) & FAPPEND) != 0) {
            lseek_fd(fd, 0, 2);
        }
        memcpy(stream->_base, &c, (size_t)width);
    } else {
        count = width;
        written = write_fd(fd, (const char *)&c, (unsigned int)width);
    }
    if (written != count) {
        stream->_flag |= IOERR;
        return EOF;
    }
    return c & (width == 1 ? 0xFF : 0xFFFF);
}

int _flsbuf(int c, FILE *stream) {
    return flush_units(c, stream, 1);
}
