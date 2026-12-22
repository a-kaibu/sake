/*
 * mmio の入れ物と手続きのやりとりの縦断シナリオ (winmm の mmioOpenA・mmioRead・mmioWrite・mmioSeek・mmioFlush・mmioSetBuffer・mmioSetInfo・
 * mmioAdvance・mmioDescend・mmioAscend・mmioCreateChunk・mmioClose と、呼び手の手続き)。
 *
 * 書くもの: 入れ物の境の前後の長さで、手続きに届く知らせの順と引数 (番地は入れ物・呼び手の変数・塊の欄のどれかの差) と、その時の MMIOINFO の
 * 位置の欄、呼び出しの後の欄。手続きが失敗したとき、足りない数を返したとき、MMIOINFO の位置を進めないときも。
 */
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

static void end(void) {
    put("\r\n");
}

static void put_at(const char *name, const void *address) {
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

static void put_fields(const MMIOINFO *info) {
    put_value(" flags", info->flags);
    put_value(" cch", (DWORD)info->buffer_size);
    put_at(" buffer", info->buffer);
    put_at(" next", info->next);
    put_at(" endread", info->end_read);
    put_at(" endwrite", info->end_write);
    put_value(" buf", (DWORD)info->buffer_offset);
    put_value(" disk", (DWORD)info->disk_offset);
}

static LONG CALLBACK procedure(MMIOINFO *info, UINT message, LONG first, LONG second) {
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

static void state(void) {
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

static void done(const char *name, DWORD got) {
    answer(name, got);
    end();
    state();
}

static void title(const char *name) {
    put(name);
    put(":\r\n");
    SetLastError(MARK);
}

static void open(const char *name, LONG size, DWORD flags) {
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

static void read(const char *name, LONG count) {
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

static void write(const char *name, LONG count) {
    int i;
    for (i = 0; i < (int)sizeof user; i++) {
        user[i] = (BYTE)(0x80 + i);
    }
    title(name);
    done(name, (DWORD)mmioWrite(mmio, user, count));
}

static void seek(const char *name, LONG offset, int origin) {
    title(name);
    done(name, (DWORD)mmioSeek(mmio, offset, origin));
}

static void flush(const char *name, UINT flags) {
    title(name);
    done(name, mmioFlush(mmio, flags));
}

static void set_buffer(const char *name, void *buffer, LONG size) {
    title(name);
    done(name, mmioSetBuffer(mmio, buffer, size, 0));
}

static void advance(const char *name, UINT flags, LONG next, DWORD dirty) {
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

static void close(const char *name, UINT flags) {
    title(name);
    answer(name, mmioClose(mmio, flags));
    end();
}

static void put_at_place(LONG at, DWORD value) {
    content[at] = (BYTE)value;
    content[at + 1] = (BYTE)(value >> 8);
    content[at + 2] = (BYTE)(value >> 16);
    content[at + 3] = (BYTE)(value >> 24);
}

static void descend(const char *name, UINT flags) {
    title(name);
    answer(name, mmioDescend(mmio, &chunk, NULL, flags));
    put_chunk(&chunk);
    end();
    state();
}

static void ascend(const char *name) {
    title(name);
    answer(name, mmioAscend(mmio, &chunk, 0));
    put_chunk(&chunk);
    end();
    state();
}

static void create(const char *name, DWORD size, UINT flags) {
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

static void reading(void) {
    open("less", ROOM, MMIO_READ);
    read("less.15", 15);
    read("less.1", 1);
    read("less.0", 0);
    read("less.2", 2);
    read("less.14", 14);
    close("less.close", 0);
    open("same", ROOM, MMIO_READ);
    read("same.16", 16);
    read("same.17", 17);
    read("same.4", 4);
    read("same.12", 12);
    read("same.28", 28);
    read("same.4b", 4);
    read("same.29", 29);
    close("same.close", 0);
    open("tail", ROOM, MMIO_READ);
    seek("tail.seek", 190, 0);
    read("tail.4", 4);
    read("tail.12", 12);
    read("tail.again", 4);
    seek("tail.start", 0, 0);
    seek("tail.end", 0, 2);
    read("tail.none", 4);
    close("tail.close", 0);
}

static void seeking(void) {
    open("seek", ROOM, MMIO_READ);
    seek("seek.cur0", 0, 1);
    seek("seek.first", 40, 0);
    read("seek.read", 4);
    seek("seek.in", 40, 0);
    seek("seek.edge", 56, 0);
    read("seek.edge.read", 1);
    seek("seek.before", 55, 0);
    seek("seek.cur", 4, 1);
    seek("seek.minus", -1, 0);
    seek("seek.below", -100, 1);
    seek("seek.back", 10, 2);
    seek("seek.over", 201, 2);
    seek("seek.origin", 5, 3);
    fail_message = 2;
    fail_value = -1;
    seek("seek.fail.end", 0, 2);
    seek("seek.fail.set", 100, 0);
    read("seek.fail.read", 4);
    fail_message = -1;
    read("seek.after", 4);
    close("seek.close", 0);
    open("bare", 0, MMIO_READ);
    seek("bare.set", 30, 0);
    seek("bare.end", 0, 2);
    seek("bare.back", 30, 0);
    read("bare.read", 5);
    seek("bare.again", 35, 0);
    read("bare.read2", 5);
    advance("bare.advance", MMIO_READ, 0, 0);
    seek("bare.move", 20, 0);
    fail_message = 2;
    read("bare.fail", 5);
    fail_message = 0;
    read("bare.fail.read", 5);
    fail_message = -1;
    still = TRUE;
    seek("bare.still", 10, 0);
    read("bare.still.read", 5);
    read("bare.still.read2", 5);
    still = FALSE;
    close("bare.close", 0);
}

static void writing(void) {
    open("put", ROOM, MMIO_READWRITE);
    write("put.0", 0);
    write("put.4", 4);
    write("put.12", 12);
    write("put.1", 1);
    write("put.15", 15);
    write("put.16", 16);
    write("put.17", 17);
    write("put.3", 3);
    write("put.29", 29);
    write("put.40", 40);
    seek("put.back", 0, 0);
    read("put.read", 4);
    write("put.over", 4);
    seek("put.over.back", 2, 0);
    seek("put.over.far", 100, 0);
    write("put.far", 4);
    read("put.far.read", 4);
    read("put.far.read16", 16);
    write("put.dirty", 2);
    seek("put.dirty.end", 0, 2);
    write("put.tail", 2);
    flush("put.flush", 0);
    flush("put.flush.clean", 0);
    write("put.tail2", 2);
    flush("put.empty", MMIO_EMPTYBUF);
    flush("put.empty.again", MMIO_EMPTYBUF);
    write("put.tail3", 2);
    set_buffer("put.buffer", room, 8);
    write("put.tail4", 2);
    set_buffer("put.buffer.none", NULL, 0);
    write("put.bare", 2);
    flush("put.bare.flush", MMIO_EMPTYBUF);
    set_buffer("put.buffer.back", room, ROOM);
    write("put.tail5", 2);
    close("put.close", 0);
    line("put.length", (DWORD)length_now);
    open("bad", ROOM, MMIO_READWRITE);
    write("bad.fill", 4);
    fail_message = 1;
    fail_value = -1;
    flush("bad.flush", 0);
    write("bad.over", 20);
    seek("bad.seek", 100, 0);
    seek("bad.end", 0, 2);
    set_buffer("bad.buffer", room, 8);
    fail_value = 2;
    flush("bad.short", 0);
    fail_message = -1;
    write("bad.again", 4);
    fail_message = 2;
    fail_value = -1;
    seek("bad.away", 60, 0);
    write("bad.away.write", 4);
    flush("bad.away.flush", 0);
    fail_message = -1;
    write("bad.dirty", 2);
    fail_message = 1;
    close("bad.close", 0);
    fail_message = 4;
    fail_value = 0x33;
    close("bad.close2", 0);
    fail_message = -1;
    close("bad.close3", 0);
}

static void advancing(void) {
    open("step", ROOM, MMIO_READWRITE);
    advance("step.read", MMIO_READ, 0, 0);
    advance("step.partial", MMIO_READ, 4, 0);
    advance("step.end", MMIO_READ, 16, 0);
    advance("step.write", MMIO_WRITE, 5, DIRTY);
    advance("step.write2", MMIO_WRITE, 16, DIRTY);
    advance("step.both", MMIO_READWRITE, 3, 0);
    advance("step.both.dirty", MMIO_READWRITE, 3, DIRTY);
    advance("step.flag3", 3, 1, 0);
    seek("step.tail", 195, 0);
    advance("step.tail.read", MMIO_READ, 0, 0);
    advance("step.tail.end", MMIO_READ, 5, 0);
    advance("step.tail.more", MMIO_READ, 0, 0);
    title("step.null");
    done("step.null", mmioAdvance(mmio, NULL, MMIO_READ));
    seek("step.back", 0, 0);
    fail_message = 0;
    fail_value = -1;
    advance("step.fail.read", MMIO_READ, 0, 0);
    fail_message = 1;
    advance("step.fail.write", MMIO_WRITE, 5, DIRTY);
    fail_message = 2;
    advance("step.fail.seek", MMIO_WRITE, 5, DIRTY);
    fail_message = -1;
    close("step.close", 0);
}

static void chunks(void) {
    open("tree", 0, MMIO_READWRITE);
    put_at_place(0, FOURCC('R', 'I', 'F', 'F'));
    put_at_place(4, 100);
    put_at_place(8, FOURCC('W', 'A', 'V', 'E'));
    put_at_place(12, FOURCC('o', 'd', 'd', ' '));
    put_at_place(16, 3);
    put_at_place(24, FOURCC('d', 'a', 't', 'a'));
    put_at_place(28, 500);
    descend("tree.riff", 0);
    chunk.id = FOURCC('d', 'a', 't', 'a');
    descend("tree.data", MMIO_FINDCHUNK);
    ascend("tree.ascend");
    descend("tree.none", 0);
    seek("tree.back", 8, 0);
    create("tree.create", 4, 0);
    write("tree.write", 5);
    ascend("tree.up");
    create("tree.list", 3, MMIO_CREATELIST);
    write("tree.list.write", 2);
    ascend("tree.list.up");
    ascend("tree.list.twice");
    fail_message = 1;
    fail_value = -1;
    create("tree.fail", 3, MMIO_CREATERIFF);
    fail_value = 2;
    create("tree.short", 3, MMIO_CREATERIFF);
    fail_message = 0;
    fail_value = -1;
    descend("tree.fail.read", 0);
    fail_message = -1;
    chunk.flags = DIRTY;
    chunk.offset = 30;
    chunk.size = 1;
    seek("tree.before", 60, 0);
    fail_message = 1;
    ascend("tree.up.fail");
    fail_message = -1;
    close("tree.close", 0);
    quiet = TRUE;
    open("full", ROOM, MMIO_READWRITE);
    quiet = FALSE;
    create("full.riff", 0, MMIO_CREATERIFF);
    write("full.write", 3);
    ascend("full.up");
    write("full.after", 10);
    chunk.flags = DIRTY;
    chunk.offset = 8;
    chunk.size = 1;
    ascend("full.far");
    seek("full.back", 0, 0);
    descend("full.down", 0);
    close("full.close", 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmiostep: start\r\n");
    reading();
    seeking();
    writing();
    advancing();
    chunks();
    put("mmiostep: end\r\n");
    ExitProcess(42);
}
