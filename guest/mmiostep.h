/* 呼び手の手続きに届く知らせを書く mmio のゲスト (mmiostep・mmiofail) の、手続きと呼び出しの道具。 */
#ifndef SAKE_GUEST_MMIOSTEP_H
#define SAKE_GUEST_MMIOSTEP_H

#include "mmio.h"

#define SIZE 200
#define ROOM 16
#define MMIO_EMPTYBUF 0x10u
#define DIRTY 0x10000000u

static BYTE content[SIZE + 64];
static BYTE room[ROOM];
static BYTE user[64];
static MMCKINFO chunk;
static HMMIO mmio;
static LONG place;
static LONG length_now;
static LONG fail_message = -1;
static LONG fail_value;
static BOOL still;
static BOOL quiet;
static DWORD told;

static inline void end(void) {
    put("\r\n");
}

static inline void put_at(const char *name, const void *address) {
    const BYTE *at = address;
    put(name);
    put("=");
    if (at == NULL) {
        put("none");
    } else if (at >= room && at <= room + ROOM) {
        put("room+");
        put_hex((DWORD)(at - room));
    } else if (at >= user && at < user + sizeof user) {
        put("user+");
        put_hex((DWORD)(at - user));
    } else if (at >= (BYTE *)&chunk && at < (BYTE *)(&chunk + 1)) {
        put("chunk+");
        put_hex((DWORD)(at - (BYTE *)&chunk));
    } else {
        put("other");
    }
}

static inline void put_fields(const MMIOINFO *info) {
    put_value(" flags", info->flags);
    put_value(" cch", (DWORD)info->buffer_size);
    put_at(" buffer", info->buffer);
    put_at(" next", info->next);
    put_at(" endread", info->end_read);
    put_at(" endwrite", info->end_write);
    put_value(" buf", (DWORD)info->buffer_offset);
    put_value(" disk", (DWORD)info->disk_offset);
}

static LRESULT CALLBACK procedure(MMIOINFO *info, UINT message, LPARAM first, LPARAM second) {
    LONG i;
    LONG count;
    if (++told > 1000) {
        put("too many messages\r\n");
        ExitProcess(3);
    }
    if (!quiet) {
        put_value("  message", message);
        if (message == 0 || message == 1 || message == 5) {
            put_at(" at", (void *)first);
        } else if (message != 3) {
            put_value(" first", (DWORD)first);
        }
        put_value(" second", (DWORD)second);
        put_fields(info);
        end();
    }
    if ((LONG)message == fail_message) {
        return fail_value;
    }
    switch (message) {
    case 0:
        count = second < length_now - place ? second : length_now - place;
        if (count < 0) {
            count = 0;
        }
        for (i = 0; i < count; i++) {
            ((BYTE *)first)[i] = content[place + i];
        }
        place += count;
        if (!still) {
            info->disk_offset += count;
        }
        return count;
    case 1:
    case 5:
        for (i = 0; i < second; i++) {
            content[place + i] = ((BYTE *)first)[i];
        }
        place += second;
        if (place > length_now) {
            length_now = place;
        }
        if (!still) {
            info->disk_offset += second;
        }
        return second;
    case 2:
        place = second == 0 ? first : second == 1 ? place + first : length_now + first;
        if (!still) {
            info->disk_offset = place;
        }
        return place;
    default:
        return 0;
    }
}

static inline void state(void) {
    MMIOINFO info;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        ((BYTE *)&info)[i] = 0;
    }
    mmioGetInfo(mmio, &info, 0);
    put("  now");
    put_fields(&info);
    end();
}

static inline void done(const char *name, DWORD got) {
    answer(name, got);
    end();
    state();
}

static inline void title(const char *name) {
    put(name);
    put(":\r\n");
    SetLastError(MARK);
}

static inline void open(const char *name, LONG size, DWORD flags) {
    MMIOINFO info;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        ((BYTE *)&info)[i] = 0;
    }
    for (i = 0; i < SIZE; i++) {
        content[i] = (BYTE)(3 * i + 1);
    }
    length_now = SIZE;
    place = 0;
    info.io_proc = (void *)procedure;
    info.buffer = size == 0 ? NULL : room;
    info.buffer_size = size;
    title(name);
    mmio = mmioOpenA("x", &info, flags);
    done(name, mmio != NULL);
}

static inline void read(const char *name, LONG count) {
    LONG got;
    int i;
    for (i = 0; i < (int)sizeof user; i++) {
        user[i] = 0xEE;
    }
    title(name);
    got = mmioRead(mmio, user, count);
    answer(name, (DWORD)got);
    put_value(" first", user[0]);
    put_value(" last", got > 0 ? user[got - 1] : 0);
    put_value(" after", got >= 0 ? user[got] : 0);
    end();
    state();
}

static inline void write(const char *name, LONG count) {
    int i;
    for (i = 0; i < (int)sizeof user; i++) {
        user[i] = (BYTE)(0x80 + i);
    }
    title(name);
    done(name, (DWORD)mmioWrite(mmio, user, count));
}

static inline void seek(const char *name, LONG offset, int origin) {
    title(name);
    done(name, (DWORD)mmioSeek(mmio, offset, origin));
}

static inline void flush(const char *name, UINT flags) {
    title(name);
    done(name, mmioFlush(mmio, flags));
}

static inline void set_buffer(const char *name, void *buffer, LONG size) {
    title(name);
    done(name, mmioSetBuffer(mmio, buffer, size, 0));
}

static inline void advance(const char *name, UINT flags, LONG next, DWORD dirty) {
    MMIOINFO info;
    MMRESULT got;
    mmioGetInfo(mmio, &info, 0);
    if (info.buffer != NULL) {
        info.next = info.buffer + next;
    }
    info.flags |= dirty;
    title(name);
    got = mmioAdvance(mmio, &info, flags);
    answer(name, got);
    put_fields(&info);
    end();
    state();
}

static inline void close(const char *name, UINT flags) {
    title(name);
    answer(name, mmioClose(mmio, flags));
    end();
}

static inline void put_at_place(LONG at, DWORD value) {
    content[at] = (BYTE)value;
    content[at + 1] = (BYTE)(value >> 8);
    content[at + 2] = (BYTE)(value >> 16);
    content[at + 3] = (BYTE)(value >> 24);
}

static inline void descend(const char *name, UINT flags) {
    title(name);
    answer(name, mmioDescend(mmio, &chunk, NULL, flags));
    put_chunk(&chunk);
    end();
    state();
}

static inline void ascend(const char *name) {
    title(name);
    answer(name, mmioAscend(mmio, &chunk, 0));
    put_chunk(&chunk);
    end();
    state();
}

static inline void create(const char *name, DWORD size, UINT flags) {
    chunk.id = FOURCC('d', 'a', 't', 'a');
    chunk.size = size;
    chunk.type = FOURCC('W', 'A', 'V', 'E');
    chunk.offset = 0x44444444;
    chunk.flags = 0x55555555;
    title(name);
    answer(name, mmioCreateChunk(mmio, &chunk, flags));
    put_chunk(&chunk);
    end();
    state();
}

#endif
