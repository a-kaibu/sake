/*
 * メモリの上のファイルへ書き、動き、入れ物をじかに使う縦断シナリオ (winmm の mmioWrite・mmioSeek・mmioCreateChunk・mmioAscend・mmioGetInfo・
 * mmioSetInfo・mmioAdvance・mmioFlush・mmioSetBuffer・mmioStringToFOURCCW)。
 *
 * 書くもの: 開く旗ごとの読み書き、入れ物の終わりを越える書き込み、全ての原点と境の mmioSeek、MMIOINFO の全ての欄 (番地は入れ物からの差)、
 * 作った塊の欄と、上がったときに直る大きさと詰め物、ずらした次の位置、伸びる入れ物、NULL の番号。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "mmio.h"

#define ROOM 48

static BYTE image[ROOM + 16];
static HMMIO mmio;
static BYTE *base;

static void end(void) {
    put("\r\n");
}

/* 入れ物からの差。NULL は none、入れ物の外は out。 */
static void put_place(const char *name, const BYTE *at) {
    if (at == NULL) {
        put(name);
        put("=none");
    } else if (base == NULL || at < base || at > base + 0x100000) {
        put(name);
        put("=out");
    } else {
        put_value(name, (DWORD)(at - base));
    }
}

static void put_info(const MMIOINFO *info) {
    put_value(" flags", info->flags);
    put_value(" code", info->io_proc_code);
    put(info->io_proc == NULL ? " proc=none" : " proc=some");
    put_value(" ret", info->error_ret);
    put(info->task == NULL ? " task=none" : " task=some");
    put_value(" cch", (DWORD)info->buffer_size);
    put_place(" buffer", info->buffer);
    put_place(" next", info->next);
    put_place(" endread", info->end_read);
    put_place(" endwrite", info->end_write);
    put_value(" bufoffset", (DWORD)info->buffer_offset);
    put_value(" diskoffset", (DWORD)info->disk_offset);
    put_value(" info0", info->info[0]);
    put_value(" info1", info->info[1]);
    put_value(" info2", info->info[2]);
    put_value(" reserved1", info->reserved1);
    put_value(" reserved2", info->reserved2);
    put(info->mmio == mmio ? " mmio=same" : info->mmio == NULL ? " mmio=none" : " mmio=other");
}

static void fill_info(MMIOINFO *info) {
    DWORD i;
    for (i = 0; i < sizeof *info; i++) {
        ((BYTE *)info)[i] = 0;
    }
}

static void dump(const char *name) {
    static const char digits[] = "0123456789abcdef";
    char text[3];
    int i;
    put(name);
    put("=");
    text[2] = 0;
    for (i = 0; i < ROOM + 4; i++) {
        text[0] = digits[image[i] >> 4];
        text[1] = digits[image[i] & 15];
        put(text);
    }
    end();
}

static void open_with(const char *name, BYTE *buffer, LONG size, DWORD grow, DWORD flags) {
    MMIOINFO info;
    int i;
    for (i = 0; i < ROOM + 16; i++) {
        image[i] = (BYTE)(0xA0 + i);
    }
    fill_info(&info);
    info.io_proc_code = FOURCC('M', 'E', 'M', ' ');
    info.buffer = buffer;
    info.buffer_size = size;
    info.info[0] = grow;
    info.error_ret = 0x77;
    SetLastError(MARK);
    mmio = mmioOpenA(NULL, &info, flags);
    answer(name, mmio != NULL);
    put_value(" ret", info.error_ret);
    end();
    base = buffer;
}

static void open(const char *name, DWORD flags) {
    open_with(name, image, ROOM, 0, flags);
}

static void close(const char *name) {
    MMRESULT got;
    SetLastError(MARK);
    got = mmioClose(mmio, 0);
    answer(name, got);
    end();
}

static void state(const char *name) {
    MMIOINFO info;
    MMRESULT got;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        ((BYTE *)&info)[i] = 0xEE;
    }
    SetLastError(MARK);
    got = mmioGetInfo(mmio, &info, 0);
    answer(name, got);
    if (got == 0) {
        if (base == NULL && info.buffer != NULL) {
            base = info.buffer;
            put_info(&info);
            base = NULL;
        } else {
            put_info(&info);
        }
    }
    end();
}

static void seek(const char *name, LONG offset, int origin) {
    LONG got;
    SetLastError(MARK);
    got = mmioSeek(mmio, offset, origin);
    answer(name, (DWORD)got);
    put_value(" at", (DWORD)mmioSeek(mmio, 0, 1));
    end();
}

static void write(const char *name, const char *text, LONG count) {
    LONG got;
    SetLastError(MARK);
    got = mmioWrite(mmio, text, count);
    answer(name, (DWORD)got);
    put_value(" at", (DWORD)mmioSeek(mmio, 0, 1));
    end();
}

static void read(const char *name, LONG count) {
    BYTE bytes[4] = {0xCC, 0xCC, 0xCC, 0xCC};
    LONG got;
    SetLastError(MARK);
    got = mmioRead(mmio, bytes, count);
    answer(name, (DWORD)got);
    put_value(" bytes", FOURCC(bytes[0], bytes[1], bytes[2], bytes[3]));
    put_value(" at", (DWORD)mmioSeek(mmio, 0, 1));
    end();
}

static void create(const char *name, MMCKINFO *chunk, UINT flags) {
    MMRESULT got;
    chunk->offset = 0x44444444;
    chunk->flags = 0x55555555;
    SetLastError(MARK);
    got = mmioCreateChunk(mmio, chunk, flags);
    answer(name, got);
    put_chunk(chunk);
    put_value(" at", (DWORD)mmioSeek(mmio, 0, 1));
    end();
}

static void ascend(const char *name, MMCKINFO *chunk) {
    MMRESULT got;
    SetLastError(MARK);
    got = mmioAscend(mmio, chunk, 0);
    answer(name, got);
    put_chunk(chunk);
    put_value(" at", (DWORD)mmioSeek(mmio, 0, 1));
    end();
}

static void set_info(const char *name, LONG next, LONG end_read, LONG end_write, DWORD flags) {
    MMIOINFO info;
    MMRESULT got;
    mmioGetInfo(mmio, &info, 0);
    info.next = info.buffer + next;
    info.end_read = info.buffer + end_read;
    info.end_write = info.buffer + end_write;
    info.flags = flags;
    SetLastError(MARK);
    got = mmioSetInfo(mmio, &info, 0);
    answer(name, got);
    end();
    state(name);
}

static void advance(const char *name, UINT flags, BOOL with_info, LONG next) {
    MMIOINFO info;
    MMRESULT got;
    fill_info(&info);
    mmioGetInfo(mmio, &info, 0);
    if (info.buffer != NULL) {
        info.next = info.buffer + next;
    }
    SetLastError(MARK);
    got = mmioAdvance(mmio, with_info ? &info : NULL, flags);
    answer(name, got);
    if (with_info) {
        put_info(&info);
    }
    end();
}

static void flush(const char *name, UINT flags) {
    MMRESULT got;
    SetLastError(MARK);
    got = mmioFlush(mmio, flags);
    answer(name, got);
    end();
}

static void set_buffer(const char *name, void *buffer, LONG size, UINT flags) {
    MMRESULT got;
    SetLastError(MARK);
    got = mmioSetBuffer(mmio, buffer, size, flags);
    answer(name, got);
    end();
}

static void fourcc(const char *name, const unsigned short *text, UINT flags) {
    DWORD got;
    SetLastError(MARK);
    got = mmioStringToFOURCCW(text, flags);
    answer(name, got);
    end();
}

static void chunk_of(MMCKINFO *chunk, DWORD id, DWORD size, DWORD type) {
    chunk->id = id;
    chunk->size = size;
    chunk->type = type;
}

void entry(void) {
    static const unsigned short wave[] = {'w', 'A', 'v', 'e', 'x', 0};
    static const unsigned short two[] = {'f', '1', 0};
    static const unsigned short none[] = {0};
    static const unsigned short wide[] = {0x3042, 'b', 0xE9, 'd', 0};
    static BYTE other[32];
    MMCKINFO riff;
    MMCKINFO chunk;
    MMIOINFO info;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmiowrite: start\r\n");

    fourcc("w.plain", wave, 0);
    fourcc("w.upper", wave, MMIO_TOUPPER);
    fourcc("w.two", two, MMIO_TOUPPER);
    fourcc("w.none", none, 0);
    fourcc("w.wide", wide, 0);

    /* 開く旗ごとの読み書きと欄。 */
    open("r.open", MMIO_READ);
    state("r.info");
    write("r.write", "abcd", 4);
    read("r.read", 4);
    chunk_of(&chunk, FOURCC('f', 'm', 't', ' '), 4, 0);
    create("r.create", &chunk, 0);
    close("r.close");
    dump("r.bytes");
    open("w.open", MMIO_WRITE);
    state("w.info");
    read("w.read", 4);
    write("w.write", "abcd", 4);
    state("w.after");
    close("w.close");
    dump("w.bytes");
    open("rw.open", MMIO_READWRITE);
    state("rw.info");
    write("rw.write", "abcd", 4);
    state("rw.after");
    read("rw.read", 4);
    write("rw.zero", "abcd", 0);
    write("rw.minus", "abcd", -1);

    /* 原点と境。 */
    seek("seek.set", 5, 0);
    seek("seek.cur", 3, 1);
    seek("seek.cur.back", -4, 1);
    seek("seek.end", 0, 2);
    seek("seek.end.back", -4, 2);
    seek("seek.end.up", 4, 2);
    seek("seek.set.end", ROOM, 0);
    seek("seek.set.past", ROOM + 1, 0);
    seek("seek.set.minus", -1, 0);
    seek("seek.cur.minus", -100, 1);
    seek("seek.origin3", 7, 3);
    seek("seek.origin.minus", 7, -1);
    /* 終わりを越える書き込み。 */
    seek("over.seek", ROOM - 2, 0);
    write("over.write", "wxyz", 4);
    state("over.info");
    write("over.again", "wxyz", 4);
    seek("fit.seek", ROOM - 4, 0);
    write("fit.write", "WXYZ", 4);
    write("fit.next", "Q", 1);
    close("rw.close");
    dump("rw.bytes");

    /* 塊を作り、書き、上がる。 */
    open("make.open", MMIO_READWRITE);
    chunk_of(&riff, 0x11111111, 0, FOURCC('W', 'A', 'V', 'E'));
    create("make.riff", &riff, MMIO_CREATERIFF);
    chunk_of(&chunk, FOURCC('f', 'm', 't', ' '), 4, 0x66666666);
    create("make.fmt", &chunk, 0);
    write("make.fmt.write", "1234", 4);
    ascend("make.fmt.ascend", &chunk);
    chunk_of(&chunk, FOURCC('o', 'd', 'd', ' '), 0, 0);
    create("make.odd", &chunk, 0);
    write("make.odd.write", "xyz", 3);
    ascend("make.odd.ascend", &chunk);
    ascend("make.odd.twice", &chunk);
    ascend("make.riff.ascend", &riff);
    state("make.info");
    close("make.close");
    dump("make.bytes");
    open("list.open", MMIO_READWRITE);
    chunk_of(&riff, 0x11111111, 9, FOURCC('I', 'N', 'F', 'O'));
    create("list.list", &riff, MMIO_CREATELIST);
    write("list.write", "abcdefgh", 8);
    seek("list.back", 14, 0);
    ascend("list.ascend", &riff);
    chunk_of(&riff, 0x11111111, 0, FOURCC('B', 'O', 'T', 'H'));
    create("list.both", &riff, MMIO_CREATERIFF | MMIO_CREATELIST);
    chunk_of(&riff, 0x11111111, 0, FOURCC('F', 'L', 'A', 'G'));
    create("list.flag", &riff, 0x100);
    close("list.close");
    dump("list.bytes");
    /* 塊の頭と詰め物が収まらない。 */
    open("tight.open", MMIO_READWRITE);
    seek("tight.seek", ROOM - 6, 0);
    chunk_of(&chunk, FOURCC('t', 'a', 'i', 'l'), 0, 0);
    create("tight.create", &chunk, 0);
    seek("tight.seek.pad", ROOM - 9, 0);
    chunk_of(&chunk, FOURCC('t', 'a', 'i', 'l'), 0, 0);
    create("tight.create.pad", &chunk, 0);
    write("tight.write", "z", 1);
    ascend("tight.ascend", &chunk);
    chunk.flags = 0x10000000;
    chunk.offset = 0x20;
    chunk.size = 0;
    seek("tight.before", 0x18, 0);
    ascend("tight.before.ascend", &chunk);
    close("tight.close");
    dump("tight.bytes");
    /* 正しい大きさの塊は、上がるときに頭を書き直さない (頭を壊しておいて見分ける)。 */
    open("same.open", MMIO_READWRITE);
    chunk_of(&chunk, FOURCC('s', 'a', 'm', 'e'), 4, 0);
    create("same.create", &chunk, 0);
    write("same.write", "1234", 4);
    image[4] = 0x99;
    ascend("same.ascend", &chunk);
    chunk.size = 5;
    ascend("same.other", &chunk);
    close("same.close");
    dump("same.bytes");

    /* 入れ物をじかに使う。 */
    open("direct.open", MMIO_READWRITE);
    set_info("direct.next", 10, ROOM, ROOM, 0);
    read("direct.read", 2);
    set_info("direct.short", 4, 8, 8, 0);
    read("direct.short.read", 4);
    read("direct.short.end", 4);
    seek("direct.short.seek", 20, 0);
    seek("direct.short.from", 0, 2);
    write("direct.short.write", "PQRSTU", 6);
    state("direct.short.info");
    set_info("direct.dirty", 4, ROOM, ROOM, 0x10000000 | MMIO_READWRITE);
    advance("direct.advance", MMIO_READ, TRUE, 12);
    state("direct.advanced");
    advance("direct.advance.end", MMIO_READ, TRUE, ROOM);
    advance("direct.advance.null", MMIO_READ, FALSE, 0);
    advance("direct.advance.write", MMIO_WRITE, TRUE, 6);
    advance("direct.advance.both", MMIO_READWRITE, TRUE, 6);
    flush("direct.flush", 0);
    flush("direct.flush.empty", 0x10);
    state("direct.flushed");
    set_buffer("direct.buffer.null", NULL, 0, 0);
    state("direct.buffer.none");
    close("direct.close");
    open("swap.open", MMIO_READWRITE);
    seek("swap.seek", 6, 0);
    set_buffer("swap.other", other, 32, 0);
    base = other;
    state("swap.info");
    write("swap.write", "mnop", 4);
    set_buffer("swap.minus", other, -1, 0);
    set_buffer("swap.flags", other, 32, 1);
    close("swap.close");
    dump("swap.bytes");

    /* 伸びる入れ物 (dwFlags の代わりに adwInfo[0] が一度に伸ばす大きさ)。 */
    open_with("grow.open", NULL, 0, 16, MMIO_READWRITE);
    state("grow.info");
    write("grow.write", "0123456789", 10);
    state("grow.first");
    write("grow.more", "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ", 36);
    state("grow.second");
    seek("grow.seek", 4, 0);
    read("grow.read", 4);
    seek("grow.end", 0, 2);
    close("grow.close");
    open_with("null.open", NULL, 0, 0, MMIO_READWRITE);
    state("null.info");
    write("null.write", "0123", 4);
    seek("null.seek", 0, 2);
    close("null.close");
    open_with("nullsize.open", NULL, 24, 0, MMIO_READWRITE);
    state("nullsize.info");
    write("nullsize.write", "0123", 4);
    seek("nullsize.seek", 0, 2);
    close("nullsize.close");
    open_with("minus.open", image, -1, 0, MMIO_READWRITE);
    if (mmio != NULL) {
        state("minus.info");
        close("minus.close");
    }

    /* 幅の広い名前の口。 */
    fill_info(&info);
    info.io_proc_code = FOURCC('M', 'E', 'M', ' ');
    info.buffer = image;
    info.buffer_size = ROOM;
    SetLastError(MARK);
    mmio = mmioOpenW(NULL, &info, MMIO_READ);
    answer("wide.open", mmio != NULL);
    end();
    base = image;
    state("wide.info");
    close("wide.close");

    /* NULL の番号。 */
    mmio = NULL;
    SetLastError(MARK);
    answer("zero.seek", (DWORD)mmioSeek(NULL, 0, 0));
    end();
    SetLastError(MARK);
    answer("zero.write", (DWORD)mmioWrite(NULL, "a", 1));
    end();
    state("zero.info");
    fill_info(&info);
    SetLastError(MARK);
    answer("zero.setinfo", mmioSetInfo(NULL, &info, 0));
    end();
    flush("zero.flush", 0);
    set_buffer("zero.buffer", NULL, 0, 0);
    SetLastError(MARK);
    answer("zero.advance", mmioAdvance(NULL, NULL, 0));
    end();
    chunk_of(&chunk, 1, 2, 3);
    chunk.offset = 0;
    chunk.flags = 0;
    SetLastError(MARK);
    answer("zero.create", mmioCreateChunk(NULL, &chunk, 0));
    put_chunk(&chunk);
    end();
    chunk.offset = 0;
    chunk.flags = 0;
    SetLastError(MARK);
    answer("zero.ascend", mmioAscend(NULL, &chunk, 0));
    end();
    put("mmiowrite: end\r\n");
    ExitProcess(42);
}
