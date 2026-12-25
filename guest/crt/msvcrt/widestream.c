#include "internal.h"

/* ---- 流れの 16 ビットの文字 (fgetwc・fputwc と getwc・putwc) ------------------------------------ */

/* 文字の形の番号の流れは、"C" のロケールの多バイトと読み替えて 1 バイトずつ扱う。バイトの形は 2 バイトをそのまま扱う。 */
static int by_bytes(const FILE *stream) {
    return (stream->_flag & IOSTRG) == 0 && fd_is_text(stream->_file);
}

static WCHAR get_wide(FILE *stream) {
    WCHAR unit;
    int filled;
    if (by_bytes(stream)) {
        filled = --stream->_cnt >= 0 ? 0xFF & *stream->_ptr++ : _filbuf(stream);
    } else if ((stream->_cnt -= 2) >= 0) {
        memcpy(&unit, stream->_ptr, sizeof(unit));
        stream->_ptr += 2;
        return unit;
    } else {
        filled = fill_units(stream, 2);
    }
    return filled == EOF ? WEOF : (WCHAR)filled;
}

static WCHAR put_wide(WCHAR unit, FILE *stream) {
    if (by_bytes(stream)) {
        char byte;
        if (wctomb(&byte, unit) < 0) {
            return WEOF;
        }
        if (--stream->_cnt >= 0) {
            *stream->_ptr++ = byte;
        } else if (_flsbuf(byte, stream) == EOF) {
            return WEOF;
        }
    } else if ((stream->_cnt -= 2) >= 0) {
        memcpy(stream->_ptr, &unit, sizeof(unit));
        stream->_ptr += 2;
    } else if (flush_units(unit, stream, 2) == EOF) {
        return WEOF;
    }
    return unit;
}

WCHAR fgetwc(FILE *stream) {
    WCHAR unit;
    if (stream == NULL) {
        invalid_parameter();
        return WEOF;
    }
    lock_stream(stream);
    unit = get_wide(stream);
    unlock_stream(stream);
    return unit;
}

WCHAR getwc(FILE *stream) {
    return fgetwc(stream);
}

WCHAR fputwc(WCHAR unit, FILE *stream) {
    WCHAR put;
    if (stream == NULL) {
        invalid_parameter();
        return WEOF;
    }
    lock_stream(stream);
    put = put_wide(unit, stream);
    unlock_stream(stream);
    return put;
}

WCHAR putwc(WCHAR unit, FILE *stream) {
    return fputwc(unit, stream);
}
