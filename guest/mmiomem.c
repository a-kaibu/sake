/*
 * メモリの上の RIFF を読む縦断シナリオ (winmm の mmioOpenA・mmioDescend・mmioAscend・mmioRead・mmioStringToFOURCCA・mmioClose)。古い体験版
 * (113f) は、読み込んだ WAVE をメモリのまま mmioOpenA('MEM ') で開き、RIFF の WAVE に降りて "fmt " を探して読み、上がって "data" を探す。
 *
 * 書くもの: 開いた後の MMIOINFO の wErrorRet、降りる・上がる・読むの答えと MMCKINFO の全ての欄、読んだ先頭の語 (読む位置を確かめる)、
 * 見つからない塊、奇数の大きさの塊の詰め物、親の塊の中だけを探すこと、終わりを越える読み込み、NULL のハンドル。各呼び出しの前に最後のエラーを
 * 1234 にする。
 */
#include "out.h"
#include "winmm.h"

typedef void *HMMIO;

/* mmsystem.h の構造体は 1 バイト詰め。 */
#pragma pack(push, 1)
typedef struct {
    DWORD flags;
    DWORD io_proc_code;
    void *io_proc;
    UINT error_ret;
    HANDLE task;
    LONG buffer_size;
    BYTE *buffer;
    BYTE *next;
    BYTE *end_read;
    BYTE *end_write;
    LONG buffer_offset;
    LONG disk_offset;
    DWORD info[3];
    DWORD reserved1;
    DWORD reserved2;
    HMMIO mmio;
} MMIOINFO;
#pragma pack(pop)

typedef struct {
    DWORD id;
    DWORD size;
    DWORD type;
    DWORD offset;
    DWORD flags;
} MMCKINFO;

IMPORT HMMIO WINAPI mmioOpenA(char *name, MMIOINFO *info, DWORD flags);
IMPORT MMRESULT WINAPI mmioClose(HMMIO mmio, UINT flags);
IMPORT LONG WINAPI mmioRead(HMMIO mmio, void *buffer, LONG count);
IMPORT MMRESULT WINAPI mmioDescend(HMMIO mmio, MMCKINFO *chunk, const MMCKINFO *parent, UINT flags);
IMPORT MMRESULT WINAPI mmioAscend(HMMIO mmio, MMCKINFO *chunk, UINT flags);
IMPORT DWORD WINAPI mmioStringToFOURCCA(LPCSTR text, UINT flags);

#define MARK 1234u
#define FOURCC(a, b, c, d) ((DWORD)(BYTE)(a) | ((DWORD)(BYTE)(b) << 8) | ((DWORD)(BYTE)(c) << 16) | ((DWORD)(BYTE)(d) << 24))
#define MMIO_TOUPPER 0x10u
#define MMIO_FINDCHUNK 0x10u
#define MMIO_FINDRIFF 0x20u
#define MMIO_FINDLIST 0x40u

static BYTE image[256];
static DWORD filled;
static HMMIO mmio;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void add(DWORD value, int bytes) {
    int i;
    for (i = 0; i < bytes; i++) {
        image[filled++] = (BYTE)(value >> (8 * i));
    }
}

/* 塊の頭と、`start` から増える中身 (奇数なら詰め物の 0)。 */
static void chunk(DWORD id, DWORD size, BYTE start) {
    DWORD i;
    add(id, 4);
    add(size, 4);
    for (i = 0; i < size; i++) {
        add(start + i, 1);
    }
    if (size & 1u) {
        add(0, 1);
    }
}

static void build(void) {
    filled = 0;
    add(FOURCC('R', 'I', 'F', 'F'), 4);
    add(0, 4);
    add(FOURCC('W', 'A', 'V', 'E'), 4);
    chunk(FOURCC('o', 'd', 'd', ' '), 5, 0x10);
    chunk(FOURCC('f', 'm', 't', ' '), 18, 0x20);
    add(FOURCC('L', 'I', 'S', 'T'), 4);
    add(4 + 8 + 4, 4);
    add(FOURCC('I', 'N', 'F', 'O'), 4);
    chunk(FOURCC('I', 'N', 'A', 'M'), 4, 0x40);
    chunk(FOURCC('d', 'a', 't', 'a'), 24, 0x50);
    image[4] = (BYTE)(filled - 8);
    /* RIFF の塊の後ろの塊。親を渡した探し方では見つからない。 */
    chunk(FOURCC('t', 'a', 'i', 'l'), 8, 0x80);
}

static void put_chunk(const MMCKINFO *info) {
    put_value(" id", info->id);
    put_value(" size", info->size);
    put_value(" type", info->type);
    put_value(" offset", info->offset);
    put_value(" flags", info->flags);
}

static void clear(MMCKINFO *info) {
    info->id = 0x11111111;
    info->size = 0x22222222;
    info->type = 0x33333333;
    info->offset = 0x44444444;
    info->flags = 0x55555555;
}

static void descend(const char *name, MMCKINFO *info, const MMCKINFO *parent, UINT flags) {
    MMRESULT got;
    SetLastError(MARK);
    got = mmioDescend(mmio, info, parent, flags);
    put_value(name, got);
    put_value(" error", GetLastError());
    put_chunk(info);
    put("\r\n");
}

static void find(const char *name, MMCKINFO *info, DWORD id, const MMCKINFO *parent, UINT flags) {
    clear(info);
    info->id = id;
    info->type = id;
    descend(name, info, parent, flags);
}

static void ascend(const char *name, MMCKINFO *info) {
    MMRESULT got;
    SetLastError(MARK);
    got = mmioAscend(mmio, info, 0);
    put_value(name, got);
    put_value(" error", GetLastError());
    put_chunk(info);
    put("\r\n");
}

/* `count` バイトを読み、答えと先頭の 4 バイトと、次のバイトが触られていないことを書く。 */
static void read(const char *name, LONG count) {
    BYTE bytes[64];
    LONG got;
    DWORD i;
    for (i = 0; i < sizeof bytes; i++) {
        bytes[i] = 0xCC;
    }
    SetLastError(MARK);
    got = mmioRead(mmio, bytes, count);
    put_value(name, (DWORD)got);
    put_value(" error", GetLastError());
    put_value(" bytes", FOURCC(bytes[0], bytes[1], bytes[2], bytes[3]));
    if (got >= 0 && got < (LONG)sizeof bytes) {
        put_value(" next", bytes[got]);
    }
    put("\r\n");
}

static void open(const char *name, LONG size) {
    MMIOINFO info;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        ((BYTE *)&info)[i] = 0;
    }
    info.io_proc_code = FOURCC('M', 'E', 'M', ' ');
    info.error_ret = 0x77;
    info.buffer = image;
    info.buffer_size = size;
    SetLastError(MARK);
    mmio = mmioOpenA(NULL, &info, 0);
    put_value(name, mmio != NULL);
    put_value(" error", GetLastError());
    put_value(" error_ret", info.error_ret);
    put_value(" flags", info.flags);
    put_value(" code", info.io_proc_code);
    put_value(" proc", info.io_proc != NULL);
    put_value(" size", (DWORD)info.buffer_size);
    put_value(" buffer", info.buffer == image);
    put_value(" next", (DWORD)(__SIZE_TYPE__)info.next);
    put_value(" mmio", info.mmio == NULL);
    put("\r\n");
}

static void close(const char *name) {
    SetLastError(MARK);
    put_value(name, mmioClose(mmio, 0));
    put_value(" error", GetLastError());
    put("\r\n");
}

static void fourcc(const char *text, UINT flags) {
    DWORD code;
    SetLastError(MARK);
    code = mmioStringToFOURCCA(text, flags);
    put("fourcc \"");
    put(text);
    put("\"");
    put_value(" flags", flags);
    put_value(" code", code);
    put_value(" error", GetLastError());
    put("\r\n");
}

/* 塊の頭 (0x6c) に置いてから、終わりが `end` の親を渡して降りる。 */
static void bound(const char *name, DWORD end) {
    MMCKINFO whole;
    MMCKINFO info;
    put(name);
    put(":\r\n");
    open("  open", (LONG)filled);
    clear(&whole);
    descend("  riff", &whole, NULL, 0);
    ascend("  ascend", &whole);
    clear(&whole);
    whole.offset = 0x10;
    whole.size = end - 0x10;
    clear(&info);
    descend("  descend", &info, &whole, 0);
    read("  read", 4);
    close("  close");
}

void entry(void) {
    MMCKINFO riff;
    MMCKINFO info;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmiomem: start\r\n");
    build();

    /* 体験版の順。 */
    open("open", (LONG)filled);
    clear(&riff);
    descend("riff", &riff, NULL, 0);
    fourcc("RIFF", MMIO_TOUPPER);
    fourcc("WAVE", MMIO_TOUPPER);
    fourcc("fmt ", 0);
    find("fmt", &info, FOURCC('f', 'm', 't', ' '), NULL, MMIO_FINDCHUNK);
    read("fmt.read", 18);
    ascend("fmt.ascend", &info);
    fourcc("data", 0);
    find("data", &info, FOURCC('d', 'a', 't', 'a'), NULL, MMIO_FINDCHUNK);
    read("data.read", 10);
    close("close");
    fourcc("data", MMIO_TOUPPER);
    fourcc("ab", 0);
    fourcc("ab", MMIO_TOUPPER);
    fourcc("abcdef", MMIO_TOUPPER);
    fourcc("", 0);

    /* 塊を順に降りて上がる。奇数の大きさの塊は詰め物の後へ上がる。 */
    open("walk.open", (LONG)filled);
    clear(&riff);
    descend("walk.riff", &riff, NULL, 0);
    clear(&info);
    descend("walk.odd", &info, &riff, 0);
    read("walk.odd.read", 2);
    ascend("walk.odd.ascend", &info);
    clear(&info);
    descend("walk.fmt", &info, &riff, 0);
    ascend("walk.fmt.ascend", &info);
    clear(&info);
    descend("walk.list", &info, &riff, 0);
    ascend("walk.list.ascend", &info);
    clear(&info);
    descend("walk.data", &info, &riff, 0);
    ascend("walk.data.ascend", &info);
    clear(&info);
    descend("walk.end", &info, &riff, 0);
    read("walk.end.read", 4);
    ascend("walk.riff.ascend", &riff);
    clear(&info);
    descend("walk.tail", &info, NULL, 0);
    read("walk.tail.read", 0);
    read("walk.tail.over", 64);
    read("walk.eof", 4);
    clear(&info);
    descend("walk.eof.descend", &info, NULL, 0);
    close("walk.close");

    /* 探し方。 */
    open("find.open", (LONG)filled);
    find("find.wave", &riff, FOURCC('W', 'A', 'V', 'E'), NULL, MMIO_FINDRIFF);
    find("find.info", &info, FOURCC('I', 'N', 'F', 'O'), &riff, MMIO_FINDLIST);
    ascend("find.info.ascend", &info);
    find("find.missing", &info, FOURCC('n', 'o', 'n', 'e'), &riff, MMIO_FINDCHUNK);
    read("find.missing.read", 4);
    close("find.close");
    open("beyond.open", (LONG)filled);
    clear(&riff);
    descend("beyond.riff", &riff, NULL, 0);
    find("beyond.parent", &info, FOURCC('t', 'a', 'i', 'l'), &riff, MMIO_FINDCHUNK);
    read("beyond.read", 4);
    close("beyond.close");
    open("free.open", (LONG)filled);
    clear(&riff);
    descend("free.riff", &riff, NULL, 0);
    find("free.tail", &info, FOURCC('t', 'a', 'i', 'l'), NULL, MMIO_FINDCHUNK);
    read("free.tail.read", 4);
    find("free.missing", &info, FOURCC('n', 'o', 'n', 'e'), NULL, MMIO_FINDCHUNK);
    read("free.missing.read", 4);
    close("free.close");
    open("wrongriff.open", (LONG)filled);
    find("wrongriff", &info, FOURCC('A', 'V', 'I', ' '), NULL, MMIO_FINDRIFF);
    close("wrongriff.close");

    /* 短く切れた像: 塊の大きさがファイルの終わりを越える。 */
    open("short.open", 40);
    clear(&riff);
    descend("short.riff", &riff, NULL, 0);
    find("short.fmt", &info, FOURCC('f', 'm', 't', ' '), &riff, MMIO_FINDCHUNK);
    read("short.read", 18);
    ascend("short.ascend", &info);
    read("short.after", 4);
    ascend("short.riff.ascend", &riff);
    read("short.riff.after", 4);
    close("short.close");
    open("tiny.open", 6);
    clear(&info);
    descend("tiny.descend", &info, NULL, 0);
    read("tiny.read", 4);
    close("tiny.close");

    /* 種類の途中で切れた RIFF。 */
    open("cut.open", 10);
    clear(&info);
    descend("cut.descend", &info, NULL, 0);
    read("cut.read", 4);
    close("cut.close");
    open("cut.find.open", 10);
    find("cut.find", &info, FOURCC('W', 'A', 'V', 'E'), NULL, MMIO_FINDRIFF);
    close("cut.find.close");

    /* 飛ばす先が終わりを越える探し方と上がり方。 */
    open("skip.open", 70);
    clear(&riff);
    descend("skip.riff", &riff, NULL, 0);
    find("skip.find", &info, FOURCC('n', 'o', 'n', 'e'), &riff, MMIO_FINDCHUNK);
    read("skip.read", 4);
    close("skip.close");
    open("up.open", 40);
    clear(&riff);
    descend("up.riff", &riff, NULL, 0);
    find("up.fmt", &info, FOURCC('f', 'm', 't', ' '), &riff, MMIO_FINDCHUNK);
    read("up.fmt.read", 2);
    ascend("up.ascend", &info);
    read("up.read", 2);
    info.offset = 0x14;
    info.size = 0xFFFFFFF0u;
    ascend("up.back", &info);
    read("up.back.read", 2);
    info.offset = 0x14;
    info.size = 0x7FFFFFFFu;
    ascend("up.large", &info);
    read("up.large.read", 2);
    info.offset = 4;
    info.size = 0xFFFFFFF0u;
    ascend("up.negative", &info);
    read("up.negative.read", 2);
    info.offset = 0x14;
    info.size = 0xFFFFFFFFu;
    ascend("up.odd", &info);
    read("up.odd.read", 2);
    close("up.close");

    /* 親の塊の終わりの境 (塊の頭は 0x6c、中身は 0x74 から)。 */
    bound("bound.6c", 0x6c);
    bound("bound.6d", 0x6d);
    bound("bound.73", 0x73);
    bound("bound.74", 0x74);
    bound("bound.75", 0x75);

    open("read.open", (LONG)filled);
    read("read.minus", -1);
    read("read.first", 4);
    close("read.close");
    open("empty.open", 0);
    read("empty.read", 4);
    clear(&info);
    descend("empty.descend", &info, NULL, 0);
    close("empty.close");

    mmio = NULL;
    close("null.close");
    read("null.read", 4);
    clear(&info);
    descend("null.descend", &info, NULL, 0);
    put("mmiomem: end\r\n");
    ExitProcess(42);
}
