/*
 * 名前のファイルの開き方の境 (winmm の mmioOpenA・mmioInstallIOProcA と kernel32)。
 *
 * 書くもの: 共有の旗ごとに、開いている間に他が読む・書くために開けるか、PARSE と GETTEMP の答え、名前だけの検索、メモリのファイルの途中までの
 * 書き込み、`+` を含む名前の拡張子からの手続き。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "mmio.h"

#define MMIO_CREATE 0x1000u
#define MMIO_PARSE 0x100u
#define MMIO_DELETE 0x200u
#define MMIO_EXIST 0x4000u
#define MMIO_ALLOCBUF 0x10000u
#define MMIO_GETTEMP 0x20000u
#define MMIO_INSTALLPROC 0x10000u
#define MMIO_REMOVEPROC 0x20000u
#define MMIO_FINDPROC 0x40000u

IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT DWORD WINAPI GetFullPathNameA(LPCSTR name, DWORD size, char *path, char **part);

static void end(void) {
    put("\r\n");
}

static HMMIO open(const char *name, char *path, DWORD flags) {
    MMIOINFO info;
    HMMIO mmio;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        ((BYTE *)&info)[i] = 0;
    }
    info.error_ret = 0x77;
    SetLastError(MARK);
    mmio = mmioOpenA(path, &info, flags);
    answer(name, mmio != NULL);
    put_value(" ret", info.error_ret);
    return mmio;
}

static void other(const char *name, DWORD access, DWORD share) {
    HANDLE handle = CreateFileA("mmioname.tmp", access, share, NULL, OPEN_EXISTING, 0, NULL);
    put(name);
    if (handle == INVALID_HANDLE_VALUE) {
        put_value("=no", GetLastError());
    } else {
        put("=yes");
        CloseHandle(handle);
    }
}

static void shared(const char *name, DWORD flags) {
    HMMIO mmio = open(name, "mmioname.tmp", flags);
    other(" read", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE);
    other(" write", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE);
    other(" alone", GENERIC_READ, FILE_SHARE_READ);
    end();
    if (mmio != NULL) {
        mmioClose(mmio, 0);
    }
}

static void held(const char *name, DWORD access, DWORD share, DWORD flags) {
    HANDLE handle = CreateFileA("mmioname.tmp", access, share, NULL, OPEN_EXISTING, 0, NULL);
    HMMIO mmio = open(name, "mmioname.tmp", flags);
    end();
    if (mmio != NULL) {
        mmioClose(mmio, 0);
    }
    CloseHandle(handle);
}

static BOOL equal(const char *left, const char *right) {
    while (*left != 0 && *left == *right) {
        left++;
        right++;
    }
    return *left == *right;
}

static LONG CALLBACK procedure(MMIOINFO *info, UINT message, LONG first, LONG second) {
    put_value("  message", message);
    put(message == 3 && first != 0 ? (const char *)first : "");
    put_value(" second", (DWORD)second);
    put_value(" code", info->io_proc_code);
    end();
    return 0;
}

/* 今のディレクトリと、その親の mmioname.tmp の大きさ。 */
static void sizes(const char *name) {
    static const char *const paths[] = {"mmioname.tmp", "..\\mmioname.tmp"};
    int i;
    put(name);
    for (i = 0; i < 2; i++) {
        HANDLE handle = CreateFileA(paths[i], GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
        put(i == 0 ? " here" : " up");
        if (handle == INVALID_HANDLE_VALUE) {
            put("=missing");
        } else {
            put_value("", GetFileSize(handle, NULL));
            CloseHandle(handle);
        }
    }
    end();
}

static void named(const char *name, char *path) {
    HMMIO mmio = open(name, path, MMIO_READ);
    end();
    if (mmio != NULL) {
        mmioClose(mmio, 0);
    }
}

void entry(void) {
    static const char text[] = "0123456789";
    static char path[260];
    static char full[260];
    static BYTE image[8];
    MMIOINFO info;
    HMMIO mmio;
    DWORD written = 0;
    DWORD i;
    char *part;
    HANDLE handle;
    MMIOPROC first;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmioname: start\r\n");
    handle = CreateFileA("mmioname.tmp", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(handle, text, 10, &written, NULL);
    CloseHandle(handle);
    shared("share.none", MMIO_READ);
    shared("share.none.write", MMIO_WRITE);
    shared("share.exclusive", MMIO_READ | 0x10);
    shared("share.denywrite", MMIO_READ | 0x20);
    shared("share.denyread", MMIO_READ | 0x30);
    shared("share.denynone", MMIO_READ | 0x40);
    shared("share.50", MMIO_READ | 0x50);
    shared("access.3", 3);
    shared("create.read", MMIO_CREATE | MMIO_READ);
    held("held.read", GENERIC_READ, FILE_SHARE_READ, MMIO_READ);
    held("held.read.write", GENERIC_READ, FILE_SHARE_READ, MMIO_WRITE);
    held("held.write", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, MMIO_READ);
    held("held.write.deny", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, MMIO_READ | 0x20);
    held("held.alone", GENERIC_READ, 0, MMIO_READ);

    for (i = 0; "mmioname.tmp"[i] != 0; i++) {
        path[i] = "mmioname.tmp"[i];
    }
    GetFullPathNameA("mmioname.tmp", sizeof full, full, &part);
    mmio = open("parse", path, MMIO_PARSE);
    put(equal(path, full) ? " full" : " other");
    end();
    for (i = 0; i < sizeof path; i++) {
        path[i] = 0;
    }
    for (i = 0; "mmionone.tmp"[i] != 0; i++) {
        path[i] = "mmionone.tmp"[i];
    }
    GetFullPathNameA("mmionone.tmp", sizeof full, full, &part);
    mmio = open("parse.none", path, MMIO_PARSE);
    put(equal(path, full) ? " full" : " other");
    end();
    named("missing.inside", "mmionone\\a.tmp");
    CreateDirectoryA("mmiodir", NULL);
    SetCurrentDirectoryA("mmiodir");
    named("search.read", "mmioname.tmp");
    sizes("search.read");
    named("search.upper", "MMIONAME.TMP");
    mmio = open("search.write", "mmioname.tmp", MMIO_WRITE);
    end();
    mmioClose(mmio, 0);
    sizes("search.write");
    mmio = open("search.readwrite", "mmioname.tmp", MMIO_READWRITE);
    end();
    mmioClose(mmio, 0);
    sizes("search.readwrite");
    open("search.exist", "mmioname.tmp", MMIO_EXIST);
    end();
    open("search.delete", "mmioname.tmp", MMIO_DELETE);
    end();
    sizes("search.delete");
    named("search.up", "..\\mmioname.tmp");
    named("search.dot", ".\\mmioname.tmp");
    named("search.none", "mmiodir\\mmioname.tmp");
    mmio = open("search.create", "mmioname.tmp", MMIO_CREATE | MMIO_WRITE);
    end();
    line("search.create.write", (DWORD)mmioWrite(mmio, "xyz", 3));
    mmioClose(mmio, 0);
    sizes("search.create");
    named("search.inside", "mmiodir\\mmioname.tmp");
    handle = CreateFileA("win.ini", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(handle, text, 7, &written, NULL);
    CloseHandle(handle);
    mmio = open("search.order", "win.ini", MMIO_READ);
    end();
    line("search.order.here", mmioSeek(mmio, 0, 2) == 7);
    mmioClose(mmio, 0);
    DeleteFileA("win.ini");
    mmio = open("search.both", "mmioname.tmp", MMIO_READ);
    end();
    line("search.both.size", (DWORD)mmioSeek(mmio, 0, 2));
    mmioClose(mmio, 0);
    DeleteFileA("mmioname.tmp");
    SetCurrentDirectoryA("..");
    RemoveDirectoryA("mmiodir");
    named("folder", ".");
    named("search.windows", "win.ini");
    named("search.system", "winmm.dll");
    named("null", NULL);
    handle = NULL;

    /* 名前の拡張子と `+`。 */
    first = mmioInstallIOProcA(FOURCC('T', 'M', 'P', ' '), procedure, MMIO_INSTALLPROC);
    line("install", first == procedure);
    named("ext.plain", "mmioname.tmp");
    named("ext.plus", "mmioname.tmp+x");
    named("ext.upper", "MMIONAME.TMP+");
    named("ext.path", "a.b\\c.tmp+d.e");
    named("ext.none", "mmioname+x");
    named("ext.two", "a.xyz+b.tmp+c");
    named("ext.long", "a.tmpx+c");
    named("ext.short", "a.tm+c");
    line("again", mmioInstallIOProcA(FOURCC('T', 'M', 'P', ' '), procedure, MMIO_INSTALLPROC) == procedure);
    line("remove1", mmioInstallIOProcA(FOURCC('T', 'M', 'P', ' '), NULL, MMIO_REMOVEPROC) == procedure);
    line("find1", mmioInstallIOProcA(FOURCC('T', 'M', 'P', ' '), NULL, MMIO_FINDPROC) == procedure);
    line("remove2", mmioInstallIOProcA(FOURCC('T', 'M', 'P', ' '), NULL, MMIO_REMOVEPROC) == procedure);
    line("find2", mmioInstallIOProcA(FOURCC('T', 'M', 'P', ' '), NULL, MMIO_FINDPROC) == procedure);
    line("global", mmioInstallIOProcA(FOURCC('T', 'M', 'P', ' '), procedure, MMIO_INSTALLPROC | 0x10000000u) == procedure);
    line("global.find", mmioInstallIOProcA(FOURCC('T', 'M', 'P', ' '), NULL, MMIO_FINDPROC) == procedure);
    line("global.remove", mmioInstallIOProcA(FOURCC('T', 'M', 'P', ' '), NULL, MMIO_REMOVEPROC) == procedure);
    line("dos.remove", mmioInstallIOProcA(FOURCC('D', 'O', 'S', ' '), NULL, MMIO_REMOVEPROC) != NULL);
    line("dos.find", mmioInstallIOProcA(FOURCC('D', 'O', 'S', ' '), NULL, MMIO_FINDPROC) != NULL);
    line("dos.install", mmioInstallIOProcA(FOURCC('D', 'O', 'S', ' '), procedure, MMIO_INSTALLPROC) == procedure);
    named("dos.open", "mmioname.tmp");
    mmioInstallIOProcA(FOURCC('D', 'O', 'S', ' '), NULL, MMIO_REMOVEPROC);

    /* 途中まで入る書き込み。 */
    for (i = 0; i < sizeof info; i++) {
        ((BYTE *)&info)[i] = 0;
    }
    info.io_proc_code = FOURCC('M', 'E', 'M', ' ');
    info.buffer = image;
    info.buffer_size = 6;
    mmio = mmioOpenA(NULL, &info, MMIO_READWRITE);
    line("part.write", (DWORD)mmioWrite(mmio, "abcdefgh", 8));
    line("part.at", (DWORD)mmioSeek(mmio, 0, 1));
    line("part.first", image[0]);
    line("part.last", image[5]);
    line("part.read", (DWORD)mmioRead(mmio, path, 20));
    line("part.close", mmioClose(mmio, 0));
    /* 確保した入れ物と、伸ばす大きさ。 */
    for (i = 0; i < 2; i++) {
        info.buffer = NULL;
        info.buffer_size = 6;
        info.info[0] = i == 0 ? 16 : 0;
        mmio = mmioOpenA(NULL, &info, MMIO_READWRITE);
        line("grow.open", mmio != NULL);
        SetLastError(MARK);
        answer("grow.write", (DWORD)mmioWrite(mmio, "abcdefgh", 8));
        end();
        mmioGetInfo(mmio, &info, 0);
        line("grow.size", (DWORD)info.buffer_size);
        SetLastError(MARK);
        answer("grow.more", (DWORD)mmioWrite(mmio, "0123456789012345678901234567890123456789", 40));
        end();
        mmioGetInfo(mmio, &info, 0);
        put_value("grow.info flags", info.flags);
        put_value(" cch", (DWORD)info.buffer_size);
        put_value(" next", (DWORD)(info.next - info.buffer));
        put_value(" endread", (DWORD)(info.end_read - info.buffer));
        put_value(" endwrite", (DWORD)(info.end_write - info.buffer));
        put_value(" info0", info.info[0]);
        end();
        line("grow.end", (DWORD)mmioSeek(mmio, 0, 2));
        line("grow.close", mmioClose(mmio, 0));
        for (written = 0; written < sizeof info; written++) {
            ((BYTE *)&info)[written] = 0;
        }
        info.io_proc_code = FOURCC('M', 'E', 'M', ' ');
    }
    line("fhopen.close", mmioClose(NULL, 0x10));
    DeleteFileA("mmioname.tmp");
    put("mmioname: end\r\n");
    ExitProcess(42);
}
