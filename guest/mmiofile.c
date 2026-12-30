/*
 * 名前のファイルを mmio で開く縦断シナリオ (winmm の mmioOpenA・mmioOpenW・mmioRead・mmioWrite・mmioSeek・mmioSetBuffer・mmioAdvance・
 * mmioGetInfo・mmioFlush・mmioClose)。DirectX SDK の WAVE の読み手 (塊の後から mmioAdvance で入れ物をじかに読む) と、書き手の形。
 *
 * 書くもの: 旗ごとの成否と wErrorRet、欄 (番地は入れ物からの差)、入れ物のあるなしの読み書きと位置、閉じた後のファイルの中身と大きさ、
 * 渡したハンドルの扱い。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "mmio.h"

#define MMIO_CREATE 0x1000u
#define MMIO_PARSE 0x100u
#define MMIO_DELETE 0x200u
#define MMIO_EXIST 0x4000u
#define MMIO_ALLOCBUF 0x10000u
#define MMIO_GETTEMP 0x20000u
#define MMIO_FHOPEN 0x10u
#define DIRTY 0x10000000u

static BYTE data[600];
static HMMIO mmio;

static void end(void) {
    put("\r\n");
}

static void zero(void *at, DWORD size) {
    DWORD i;
    for (i = 0; i < size; i++) {
        ((BYTE *)at)[i] = 0;
    }
}

static void put_place(const char *name, const BYTE *base, const BYTE *at) {
    if (at == NULL) {
        put(name);
        put("=none");
    } else {
        put_value(name, (DWORD)(at - base));
    }
}

static void put_info(const MMIOINFO *info) {
    put_value(" flags", info->flags);
    put_value(" code", info->io_proc_code);
    put(info->io_proc == NULL ? " proc=none" : " proc=some");
    put_value(" ret", info->error_ret);
    put_value(" cch", (DWORD)info->buffer_size);
    put(info->buffer == NULL ? " buffer=none" : " buffer=some");
    put_place(" next", info->buffer, info->next);
    put_place(" endread", info->buffer, info->end_read);
    put_place(" endwrite", info->buffer, info->end_write);
    put_value(" bufoffset", (DWORD)info->buffer_offset);
    put_value(" diskoffset", (DWORD)info->disk_offset);
    put(info->info[0] == 0 ? " info0=none" : " info0=some");
    put_value(" info1", info->info[1]);
    put_value(" info2", info->info[2]);
}

static void open(const char *name, char *path, DWORD flags) {
    MMIOINFO info;
    zero(&info, sizeof info);
    info.error_ret = 0x77;
    SetLastError(MARK);
    mmio = mmioOpenA(path, &info, flags);
    answer(name, mmio != NULL);
    put_value(" ret", info.error_ret);
    end();
}

static void state(const char *name) {
    MMIOINFO info;
    MMRESULT got;
    zero(&info, sizeof info);
    SetLastError(MARK);
    got = mmioGetInfo(mmio, &info, 0);
    answer(name, got);
    put_info(&info);
    end();
}

static void close(const char *name, UINT flags) {
    MMRESULT got;
    SetLastError(MARK);
    got = mmioClose(mmio, flags);
    answer(name, got);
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

static void read(const char *name, LONG count) {
    static BYTE bytes[600];
    LONG got;
    DWORD sum = 0;
    LONG i;
    zero(bytes, sizeof bytes);
    SetLastError(MARK);
    got = mmioRead(mmio, bytes, count);
    answer(name, (DWORD)got);
    for (i = 0; i < got; i++) {
        sum = sum * 31 + bytes[i];
    }
    put_value(" bytes", FOURCC(bytes[0], bytes[1], bytes[2], bytes[3]));
    put_value(" sum", sum);
    put_value(" at", (DWORD)mmioSeek(mmio, 0, 1));
    end();
}

static void write(const char *name, const void *text, LONG count) {
    LONG got;
    SetLastError(MARK);
    got = mmioWrite(mmio, text, count);
    answer(name, (DWORD)got);
    put_value(" at", (DWORD)mmioSeek(mmio, 0, 1));
    end();
}

static void flush(const char *name, UINT flags) {
    MMRESULT got;
    SetLastError(MARK);
    got = mmioFlush(mmio, flags);
    answer(name, got);
    end();
}

static void set_buffer(const char *name, void *buffer, LONG size) {
    MMRESULT got;
    SetLastError(MARK);
    got = mmioSetBuffer(mmio, buffer, size, 0);
    answer(name, got);
    end();
}

/* 名前のファイルの大きさと中身の先頭 64 バイトの和。 */
static void file(const char *name, LPCSTR path) {
    static BYTE bytes[600];
    DWORD got = 0;
    DWORD sum = 0;
    DWORD i;
    HANDLE handle = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
    put(name);
    if (handle == INVALID_HANDLE_VALUE) {
        put("=missing\r\n");
        return;
    }
    ReadFile(handle, bytes, sizeof bytes, &got, NULL);
    CloseHandle(handle);
    for (i = 0; i < got; i++) {
        sum = sum * 31 + bytes[i];
    }
    put_value(" size", got);
    put_value(" sum", sum);
    end();
}

static void make(LPCSTR path, DWORD size) {
    DWORD written = 0;
    HANDLE handle = CreateFileA(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(handle, data, size, &written, NULL);
    CloseHandle(handle);
}

static void add(DWORD *at, DWORD value) {
    data[(*at)++] = (BYTE)value;
    data[(*at)++] = (BYTE)(value >> 8);
    data[(*at)++] = (BYTE)(value >> 16);
    data[(*at)++] = (BYTE)(value >> 24);
}

/* DirectX SDK の WAVE の読み手: 頭を降り、入れ物の端まで来るたびに mmioAdvance する。 */
static void stream(const char *name, DWORD flags) {
    MMCKINFO riff;
    MMCKINFO chunk;
    MMIOINFO info;
    DWORD sum = 0;
    DWORD i;
    DWORD advanced = 0;
    MMRESULT got = 0;
    zero(&riff, sizeof riff);
    zero(&chunk, sizeof chunk);
    open(name, "mmiofile.tmp", flags);
    SetLastError(MARK);
    answer("stream.riff", mmioDescend(mmio, &riff, NULL, 0));
    put_chunk(&riff);
    end();
    chunk.id = FOURCC('d', 'a', 't', 'a');
    SetLastError(MARK);
    answer("stream.data", mmioDescend(mmio, &chunk, &riff, MMIO_FINDCHUNK));
    put_chunk(&chunk);
    end();
    zero(&info, sizeof info);
    mmioGetInfo(mmio, &info, 0);
    put_info(&info);
    end();
    for (i = 0; i < chunk.size && got == 0; i++) {
        if (info.next == info.end_read) {
            got = mmioAdvance(mmio, &info, MMIO_READ);
            advanced++;
            if (got != 0 || info.next == info.end_read) {
                break;
            }
        }
        sum = sum * 31 + *info.next++;
    }
    put_value("stream.sum", sum);
    put_value(" got", got);
    put_value(" bytes", i);
    put_value(" advanced", advanced);
    end();
    put_info(&info);
    end();
    SetLastError(MARK);
    answer("stream.set", mmioSetInfo(mmio, &info, 0));
    end();
    state("stream.after");
    seek("stream.at", 0, 1);
    close("stream.close", 0);
}

void entry(void) {
    static BYTE room[64];
    static unsigned short wide[] = {'m', 'm', 'i', 'o', 'f', 'i', 'l', 'e', '.', 't', 'm', 'p', 0};
    MMIOINFO info;
    MMCKINFO chunk;
    HANDLE handle;
    DWORD at = 0;
    DWORD got = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmiofile: start\r\n");
    for (at = 0; at < sizeof data; at++) {
        data[at] = (BYTE)(at * 7 + 3);
    }
    at = 0;
    add(&at, FOURCC('R', 'I', 'F', 'F'));
    add(&at, 592);
    add(&at, FOURCC('W', 'A', 'V', 'E'));
    add(&at, FOURCC('f', 'm', 't', ' '));
    add(&at, 16);
    at += 16;
    add(&at, FOURCC('d', 'a', 't', 'a'));
    add(&at, 556);
    make("mmiofile.tmp", 600);

    /* 開き方。 */
    open("missing.open", "mmionone.tmp", MMIO_READ);
    open("missing.write", "mmionone.tmp", MMIO_WRITE);
    file("missing.file", "mmionone.tmp");
    open("missing.folder", "mmionone\\a.tmp", MMIO_CREATE | MMIO_WRITE);
    SetLastError(MARK);
    answer("missing.noinfo", mmioOpenA("mmionone.tmp", NULL, MMIO_READ) != NULL);
    end();
    open("empty.name", "", MMIO_READ);
    open("exist.yes", "mmiofile.tmp", MMIO_EXIST);
    open("exist.no", "mmionone.tmp", MMIO_EXIST);

    /* 入れ物なしの読み。 */
    open("plain.open", "mmiofile.tmp", MMIO_READ);
    state("plain.info");
    read("plain.read", 100);
    state("plain.read.info");
    seek("plain.set", 590, 0);
    read("plain.tail", 100);
    read("plain.end", 4);
    seek("plain.past", 700, 0);
    read("plain.past.read", 4);
    seek("plain.minus", -1, 0);
    seek("plain.back", -10, 2);
    seek("plain.cur", -20, 1);
    seek("plain.origin3", 1, 3);
    write("plain.write", "abcd", 4);
    zero(&info, sizeof info);
    mmioGetInfo(mmio, &info, 0);
    SetLastError(MARK);
    answer("plain.advance", mmioAdvance(mmio, &info, MMIO_READ));
    put_info(&info);
    end();
    flush("plain.flush", 0);
    set_buffer("plain.buffer", NULL, 40);
    state("plain.buffer.info");
    read("plain.buffer.read", 10);
    state("plain.buffer.after");
    seek("plain.buffer.near", 575, 0);
    state("plain.buffer.near.info");
    seek("plain.buffer.far", 10, 0);
    state("plain.buffer.far.info");
    read("plain.buffer.long", 100);
    state("plain.buffer.long.info");
    set_buffer("plain.own", room, 64);
    state("plain.own.info");
    read("plain.own.read", 4);
    set_buffer("plain.none", NULL, 0);
    state("plain.none.info");
    close("plain.close", 0);

    /* 入れ物つきの読み (DirectX SDK の形)。 */
    stream("stream.alloc", MMIO_ALLOCBUF | MMIO_READ);
    stream("stream.plain", MMIO_READ);
    zero(&info, sizeof info);
    info.buffer_size = 50;
    SetLastError(MARK);
    mmio = mmioOpenA("mmiofile.tmp", &info, MMIO_READ | MMIO_ALLOCBUF);
    answer("sized.open", mmio != NULL);
    end();
    state("sized.info");
    read("sized.read", 120);
    state("sized.after");
    seek("sized.end", 0, 2);
    state("sized.end.info");
    seek("sized.start", 0, 0);
    read("sized.again", 4);
    close("sized.close", 0);
    zero(&info, sizeof info);
    info.buffer_size = 64;
    info.buffer = room;
    SetLastError(MARK);
    mmio = mmioOpenA("mmiofile.tmp", &info, MMIO_READ);
    answer("own.open", mmio != NULL);
    end();
    state("own.info");
    read("own.read", 10);
    state("own.after");
    close("own.close", 0);
    SetLastError(MARK);
    mmio = mmioOpenW(wide, NULL, MMIO_READ);
    answer("wide.open", mmio != NULL);
    end();
    read("wide.read", 4);
    close("wide.close", 0);

    /* 書き。 */
    open("make.open", "mmiomake.tmp", MMIO_CREATE | MMIO_WRITE);
    state("make.info");
    write("make.write", data, 100);
    read("make.read", 4);
    seek("make.seek", 10, 0);
    write("make.over", "abcd", 4);
    seek("make.past", 150, 0);
    write("make.hole", "wxyz", 4);
    close("make.close", 0);
    file("make.file", "mmiomake.tmp");
    open("again.open", "mmiomake.tmp", MMIO_READWRITE | MMIO_ALLOCBUF);
    state("again.info");
    read("again.read", 8);
    write("again.write", "ABCD", 4);
    state("again.after");
    file("again.before", "mmiomake.tmp");
    flush("again.flush", 0);
    state("again.flushed");
    file("again.flushed.file", "mmiomake.tmp");
    write("again.write.more", "EFGH", 4);
    flush("again.empty", 0x10);
    state("again.emptied");
    seek("again.end", 0, 2);
    write("again.grow", "tail", 4);
    state("again.grown");
    zero(&info, sizeof info);
    mmioGetInfo(mmio, &info, 0);
    *info.next++ = 'Z';
    info.flags |= DIRTY;
    SetLastError(MARK);
    answer("again.advance", mmioAdvance(mmio, &info, MMIO_WRITE));
    put_info(&info);
    end();
    SetLastError(MARK);
    answer("again.setinfo", mmioSetInfo(mmio, &info, 0));
    end();
    close("again.close", 0);
    file("again.file", "mmiomake.tmp");
    open("riff.open", "mmiomake.tmp", MMIO_CREATE | MMIO_READWRITE | MMIO_ALLOCBUF);
    file("riff.truncated", "mmiomake.tmp");
    zero(&chunk, sizeof chunk);
    chunk.type = FOURCC('W', 'A', 'V', 'E');
    SetLastError(MARK);
    answer("riff.create", mmioCreateChunk(mmio, &chunk, MMIO_CREATERIFF));
    put_chunk(&chunk);
    end();
    write("riff.write", "abcde", 5);
    SetLastError(MARK);
    answer("riff.ascend", mmioAscend(mmio, &chunk, 0));
    put_chunk(&chunk);
    end();
    seek("riff.at", 0, 1);
    close("riff.close", 0);
    file("riff.file", "mmiomake.tmp");

    /* 開いたハンドルを渡す。 */
    handle = CreateFileA("mmiofile.tmp", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    SetFilePointer(handle, 20, NULL, 0);
    zero(&info, sizeof info);
    info.info[0] = (DWORD)(__SIZE_TYPE__)handle;
    SetLastError(MARK);
    mmio = mmioOpenA(NULL, &info, MMIO_READ | MMIO_ALLOCBUF);
    answer("handle.open", mmio != NULL);
    put_value(" ret", info.error_ret);
    end();
    state("handle.info");
    read("handle.read", 4);
    close("handle.close", MMIO_FHOPEN);
    SetLastError(MARK);
    answer("handle.alive", (DWORD)ReadFile(handle, room, 4, &got, NULL));
    end();
    zero(&info, sizeof info);
    info.info[0] = (DWORD)(__SIZE_TYPE__)handle;
    info.io_proc_code = FOURCC('D', 'O', 'S', ' ');
    SetLastError(MARK);
    mmio = mmioOpenA(NULL, &info, MMIO_READ);
    answer("dos.open", mmio != NULL);
    end();
    read("dos.read", 4);
    close("dos.close", 0);
    SetLastError(MARK);
    answer("dos.gone", (DWORD)ReadFile(handle, room, 4, &got, NULL));
    end();

    /* 消す・名前を調べる。 */
    open("delete.yes", "mmiomake.tmp", MMIO_DELETE);
    file("delete.file", "mmiomake.tmp");
    open("delete.no", "mmiomake.tmp", MMIO_DELETE);
    DeleteFileA("mmiofile.tmp");
    put("mmiofile: end\r\n");
    ExitProcess(42);
}
