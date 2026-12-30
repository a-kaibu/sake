/*
 * 呼び手の手続きを通す mmio の縦断シナリオ (winmm の mmioInstallIOProcA・mmioOpenA・mmioSendMessage と、手続きに届く知らせ)。
 *
 * 書くもの: 据える・探す・外すの答え、開く・読む・動く・書く・閉じるの間に手続きへ届いた知らせの番号と引数 (番地は種類だけ) と、その時の
 * MMIOINFO の位置の欄。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "mmio.h"

#define MMIO_INSTALLPROC 0x10000u
#define MMIO_REMOVEPROC 0x20000u
#define MMIO_FINDPROC 0x40000u
#define MMIO_GLOBALPROC 0x10000000u
#define MMIO_ALLOCBUF 0x10000u
#define SIZE 100

static HMMIO mmio;
static LONG place;
static LONG refuse;

static void end(void) {
    put("\r\n");
}

static void copy(BYTE *to, const BYTE *from, LONG count) {
    while (count-- > 0) {
        *to++ = *from++;
    }
}

/* 位置 i のバイトが 5i+1 の、100 バイトのファイル。 */
static LRESULT CALLBACK procedure(MMIOINFO *info, UINT message, LPARAM first, LPARAM second) {
    BYTE bytes[SIZE];
    LONG i;
    put_value("  message", message);
    if (message == 0 || message == 1 || message == 5) {
        put_value(" count", (DWORD)second);
    } else if (message == 3 || message == 6) {
        put(first == 0 ? " name=none" : " name=");
        if (first != 0) {
            put((const char *)first);
        }
        put_value(" second", (DWORD)second);
    } else {
        put_value(" first", (DWORD)first);
        put_value(" second", (DWORD)second);
    }
    put_value(" flags", info->flags);
    put_value(" code", info->io_proc_code);
    put_value(" disk", (DWORD)info->disk_offset);
    put_value(" bufoffset", (DWORD)info->buffer_offset);
    put_value(" cch", (DWORD)info->buffer_size);
    put_value(" info0", info->info[0]);
    end();
    if (refuse != 0) {
        return refuse;
    }
    for (i = 0; i < SIZE; i++) {
        bytes[i] = (BYTE)(5 * i + 1);
    }
    switch (message) {
    case 3:
        place = 0;
        info->info[0] = 0x55;
        return 0;
    case 4:
        return 0;
    case 0: {
        LONG count = second < SIZE - place ? second : SIZE - place;
        if (count < 0) {
            count = 0;
        }
        copy((BYTE *)first, bytes + place, count);
        place += count;
        info->disk_offset += count;
        return count;
    }
    case 1:
    case 5:
        place += second;
        info->disk_offset += second;
        return second;
    case 2:
        if (second == 0) {
            place = first;
        } else if (second == 1) {
            place += first;
        } else {
            place = SIZE + first;
        }
        info->disk_offset = place;
        return place;
    default:
        return 0x1234;
    }
}

static void install(const char *name, DWORD code, MMIOPROC proc, DWORD flags) {
    MMIOPROC got;
    SetLastError(MARK);
    got = mmioInstallIOProcA(code, proc, flags);
    answer(name, got == procedure);
    put(got == NULL ? " none" : " some");
    end();
}

static void open(const char *name, char *path, DWORD code, MMIOPROC proc, DWORD flags) {
    MMIOINFO info;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        ((BYTE *)&info)[i] = 0;
    }
    info.io_proc_code = code;
    info.io_proc = (void *)proc;
    info.error_ret = 0x77;
    SetLastError(MARK);
    mmio = mmioOpenA(path, &info, flags);
    answer(name, mmio != NULL);
    put_value(" ret", info.error_ret);
    put_value(" info0", info.info[0]);
    end();
}

static void read(const char *name, LONG count) {
    static BYTE bytes[200];
    LONG got;
    LONG i;
    for (i = 0; i < (LONG)sizeof bytes; i++) {
        bytes[i] = 0;
    }
    SetLastError(MARK);
    got = mmioRead(mmio, bytes, count);
    answer(name, (DWORD)got);
    put_value(" bytes", FOURCC(bytes[0], bytes[1], bytes[2], bytes[3]));
    end();
}

static void seek(const char *name, LONG offset, int origin) {
    LONG got;
    SetLastError(MARK);
    got = mmioSeek(mmio, offset, origin);
    answer(name, (DWORD)got);
    end();
}

static void close(const char *name, UINT flags) {
    MMRESULT got;
    SetLastError(MARK);
    got = mmioClose(mmio, flags);
    answer(name, got);
    end();
}

void entry(void) {
    DWORD arc = FOURCC('A', 'R', 'C', ' ');
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmioproc: start\r\n");
    install("find.none", arc, NULL, MMIO_FINDPROC);
    install("remove.none", arc, NULL, MMIO_REMOVEPROC);
    install("find.dos", FOURCC('D', 'O', 'S', ' '), NULL, MMIO_FINDPROC);
    install("find.mem", FOURCC('M', 'E', 'M', ' '), NULL, MMIO_FINDPROC);
    install("install.null", arc, NULL, MMIO_INSTALLPROC);
    install("install", arc, procedure, MMIO_INSTALLPROC);
    install("find", arc, NULL, MMIO_FINDPROC);
    install("find.lower", FOURCC('a', 'r', 'c', ' '), NULL, MMIO_FINDPROC);
    install("flags.none", arc, procedure, 0);

    open("code.open", "some.name", arc, NULL, MMIO_READ);
    read("code.read", 10);
    read("code.more", 200);
    seek("code.seek", 5, 0);
    seek("code.cur", 5, 1);
    seek("code.end", -5, 2);
    SetLastError(MARK);
    answer("code.send", (DWORD)mmioSendMessage(mmio, 0x8001, 7, 8));
    end();
    close("code.close", 0);
    open("alloc.open", NULL, arc, NULL, MMIO_READ | MMIO_ALLOCBUF);
    read("alloc.read", 10);
    read("alloc.more", 50);
    seek("alloc.seek", 5, 0);
    seek("alloc.end", 0, 2);
    close("alloc.close", 0);
    open("name.open", "pack.arc+inside.wav", 0, NULL, MMIO_READ);
    if (mmio != NULL) {
        read("name.read", 4);
        close("name.close", 0);
    }
    open("plain.open", "pack.arc", 0, NULL, MMIO_READ);
    if (mmio != NULL) {
        close("plain.close", 0);
    }
    open("proc.open", "direct", 0, procedure, MMIO_READWRITE);
    SetLastError(MARK);
    answer("proc.write", (DWORD)mmioWrite(mmio, "abcd", 4));
    end();
    close("proc.close", 0x10);
    refuse = 0x105;
    open("refuse.open", "refused", arc, NULL, MMIO_READ);
    refuse = 0;
    open("exist.open", "asked", arc, NULL, 0x4000);
    open("delete.open", "gone", arc, NULL, 0x200);
    install("remove", arc, NULL, MMIO_REMOVEPROC);
    install("find.removed", arc, NULL, MMIO_FINDPROC);
    open("unknown.open", "some.name", arc, NULL, MMIO_READ);
    put("mmioproc: end\r\n");
    ExitProcess(42);
}
