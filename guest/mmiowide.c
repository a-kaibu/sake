/*
 * mmio の UTF-16 の入口 (winmm の mmioOpenW・mmioInstallIOProcW) と、手続きに届く名前の形。
 *
 * 書くもの: A と W で据えた手続きに、A と W の開く関数から届く名前のバイト、A と W の据える・探すの行き来、W の名前の調べる・消す・作る・
 * 完全な名前にする旗の答えと、答えの後の名前の入れ物。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "mmio.h"

#define MMIO_CREATE 0x1000u
#define MMIO_PARSE 0x100u
#define MMIO_DELETE 0x200u
#define MMIO_EXIST 0x4000u
#define MMIO_INSTALLPROC 0x10000u
#define MMIO_REMOVEPROC 0x20000u
#define MMIO_FINDPROC 0x40000u

typedef unsigned short WORD16;

IMPORT MMIOPROC WINAPI mmioInstallIOProcW(DWORD code, MMIOPROC proc, DWORD flags);

static void end(void) {
    put("\r\n");
}

/* ANSI の名前を書く。ASCII でないバイトは \x と十六進の 2 桁にする (出力は UTF-8 の文字列なので)。 */
static void put_name(const BYTE *name) {
    static const char digits[] = "0123456789abcdef";
    for (; *name != 0; name++) {
        char text[5] = {'\\', 'x', 0, 0, 0};
        if (*name < 0x80) {
            text[0] = (char)*name;
            text[1] = 0;
        } else {
            text[2] = digits[*name >> 4];
            text[3] = digits[*name & 15];
        }
        put(text);
    }
}

static LRESULT CALLBACK procedure(MMIOINFO *info, UINT message, LPARAM first, LPARAM second) {
    const BYTE *name = (const BYTE *)first;
    put_value("  message", message);
    put_value(" second", (DWORD)second);
    put_value(" code", info->io_proc_code);
    if (message == 3 && name != NULL) {
        /* UTF-16 なら二つ目のバイトが 0 (名前の一つ目の文字はどれも ASCII)。 */
        put(name[1] == 0 ? " name=wide" : " name=");
        if (name[1] != 0) {
            put_name(name);
        }
    }
    end();
    return 0;
}

static void widen(WORD16 *to, const char *from) {
    int i;
    for (i = 0; i < 260; i++) {
        to[i] = 0;
    }
    for (i = 0; from[i] != 0; i++) {
        to[i] = (WORD16)(BYTE)from[i];
    }
}

static void clear(MMIOINFO *info, DWORD code, MMIOPROC proc) {
    DWORD i;
    for (i = 0; i < sizeof *info; i++) {
        ((BYTE *)info)[i] = 0;
    }
    info->io_proc_code = code;
    info->io_proc = (void *)proc;
    info->error_ret = 0x77;
}

static void open_narrow(const char *name, const char *text, DWORD code, MMIOPROC proc, DWORD flags) {
    static char path[260];
    MMIOINFO info;
    HMMIO mmio;
    int i;
    for (i = 0; i < 260; i++) {
        path[i] = 0;
    }
    for (i = 0; text[i] != 0; i++) {
        path[i] = text[i];
    }
    clear(&info, code, proc);
    SetLastError(MARK);
    mmio = mmioOpenA(path, &info, flags);
    answer(name, mmio != NULL);
    put_value(" ret", info.error_ret);
    end();
    if (mmio != NULL && (flags & (MMIO_EXIST | MMIO_DELETE | MMIO_PARSE)) == 0) {
        mmioClose(mmio, 0);
    }
}

static WORD16 wide[260];

static void open_wide(const char *name, const char *text, DWORD code, MMIOPROC proc, DWORD flags) {
    MMIOINFO info;
    HMMIO mmio;
    DWORD sum = 0;
    int i;
    int length = 0;
    if (text != NULL) {
        widen(wide, text);
    }
    clear(&info, code, proc);
    SetLastError(MARK);
    mmio = mmioOpenW(wide, &info, flags);
    answer(name, mmio != NULL);
    put_value(" ret", info.error_ret);
    for (i = 0; i < 260; i++) {
        if (wide[i] != 0) {
            length = i + 1;
        }
    }
    /* 完全な名前は動かす所によって違うので、終わりの 12 文字の和と、入れ物が区切りを含むかを書く。 */
    for (i = length > 12 ? length - 12 : 0; i < length; i++) {
        sum = sum * 31 + wide[i];
    }
    put_value(" tail", sum);
    put(length > 2 && wide[1] == ':' && wide[2] == '\\' ? " full" : " bare");
    end();
    if (mmio != NULL && (flags & (MMIO_EXIST | MMIO_DELETE | MMIO_PARSE)) == 0) {
        mmioClose(mmio, 0);
    }
}

static void both(const char *title, DWORD code) {
    put(title);
    put(":\r\n");
    open_narrow("narrow", "ab", code, NULL, MMIO_READ);
    open_wide("wide", "ab", code, NULL, MMIO_READ);
    open_wide("wide.exist", "ab", code, NULL, MMIO_EXIST);
    open_wide("wide.parse", "ab", code, NULL, MMIO_PARSE);
}

/* 据えていない符号で、在るか無いファイルを開く。開けたファイルの符号と、手続きが 'DOS ' のものかを書く。 */
static void unknown(const char *name, char *path) {
    MMIOINFO info;
    HMMIO mmio;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        ((BYTE *)&info)[i] = 0;
    }
    info.io_proc_code = FOURCC('N', 'O', 'N', 'E');
    SetLastError(MARK);
    mmio = mmioOpenA(path, &info, MMIO_READ);
    answer(name, mmio != NULL);
    put_value(" ret", info.error_ret);
    if (mmio != NULL) {
        mmioGetInfo(mmio, &info, 0);
        put_value(" code", info.io_proc_code);
        put(info.io_proc == (void *)mmioInstallIOProcA(FOURCC('D', 'O', 'S', ' '), NULL, MMIO_FINDPROC) ? " dos" : " other");
        mmioClose(mmio, 0);
    }
    end();
}

void entry(void) {
    DWORD narrow = FOURCC('N', 'A', 'R', ' ');
    DWORD broad = FOURCC('W', 'I', 'D', ' ');
    HANDLE handle;
    DWORD written = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmiowide: start\r\n");
    line("install.narrow", mmioInstallIOProcA(narrow, procedure, MMIO_INSTALLPROC) == procedure);
    line("install.wide", mmioInstallIOProcW(broad, procedure, MMIO_INSTALLPROC) == procedure);
    line("find.narrow.wide", mmioInstallIOProcW(narrow, NULL, MMIO_FINDPROC) == procedure);
    line("find.wide.narrow", mmioInstallIOProcA(broad, NULL, MMIO_FINDPROC) == procedure);
    both("narrow", narrow);
    both("wide", broad);
    put("given:\r\n");
    open_narrow("narrow", "ab", 0, procedure, MMIO_READ);
    open_wide("wide", "ab", 0, procedure, MMIO_READ);
    put("code:\r\n");
    open_narrow("narrow.code", "ab", broad, procedure, MMIO_READ);
    open_wide("wide.code", "ab", narrow, procedure, MMIO_READ);
    put("extension:\r\n");
    open_narrow("narrow.wid", "a.wid+b", 0, NULL, MMIO_READ);
    open_wide("wide.wid", "a.wid+b", 0, NULL, MMIO_READ);
    open_narrow("narrow.nar", "a.nar+b", 0, NULL, MMIO_READ);
    open_wide("wide.nar", "a.nar+b", 0, NULL, MMIO_READ);
    put("unmapped:\r\n");
    widen(wide, "a");
    wide[1] = 0x3042;
    open_wide("wide.nar", NULL, narrow, NULL, MMIO_READ);
    widen(wide, "a");
    wide[1] = 0x3042;
    open_wide("wide.wid", NULL, broad, NULL, MMIO_READ);
    widen(wide, "abcd");
    wide[1] = 0x0100;
    wide[2] = 0xFF41;
    wide[3] = 0xE9;
    open_wide("wide.near", NULL, narrow, NULL, MMIO_READ);
    line("remove.narrow.wide", mmioInstallIOProcW(narrow, NULL, MMIO_REMOVEPROC) == procedure);
    line("remove.wide.narrow", mmioInstallIOProcA(broad, NULL, MMIO_REMOVEPROC) == procedure);
    line("find.dos", mmioInstallIOProcW(FOURCC('D', 'O', 'S', ' '), NULL, MMIO_FINDPROC) == mmioInstallIOProcA(FOURCC('D', 'O', 'S', ' '), NULL, MMIO_FINDPROC));
    line("find.mem", mmioInstallIOProcW(FOURCC('M', 'E', 'M', ' '), NULL, MMIO_FINDPROC) == mmioInstallIOProcA(FOURCC('M', 'E', 'M', ' '), NULL, MMIO_FINDPROC));

    put("files:\r\n");
    handle = CreateFileA("mmiowide.tmp", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(handle, "0123456789", 10, &written, NULL);
    CloseHandle(handle);
    open_wide("read", "mmiowide.tmp", 0, NULL, MMIO_READ);
    unknown("unknown", "mmiowide.tmp");
    unknown("unknown.none", "mmionone.tmp");
    open_wide("none", "mmionone.tmp", 0, NULL, MMIO_READ);
    open_wide("empty", "", 0, NULL, MMIO_READ);
    open_wide("folder", ".", 0, NULL, MMIO_READ);
    open_wide("missing.inside", "mmionone\\a.tmp", 0, NULL, MMIO_CREATE | MMIO_WRITE);
    open_wide("exist", "mmiowide.tmp", 0, NULL, MMIO_EXIST);
    open_wide("exist.none", "mmionone.tmp", 0, NULL, MMIO_EXIST);
    open_wide("exist.inside", "mmionone\\a.tmp", 0, NULL, MMIO_EXIST);
    open_wide("exist.folder", ".", 0, NULL, MMIO_EXIST);
    open_wide("exist.empty", "", 0, NULL, MMIO_EXIST);
    open_wide("parse", "mmiowide.tmp", 0, NULL, MMIO_PARSE);
    open_wide("parse.none", "mmionone.tmp", 0, NULL, MMIO_PARSE);
    open_wide("parse.empty", "", 0, NULL, MMIO_PARSE);
    open_wide("create", "mmiowide.tmp", 0, NULL, MMIO_CREATE | MMIO_WRITE);
    open_wide("delete", "mmiowide.tmp", 0, NULL, MMIO_DELETE);
    open_wide("delete.none", "mmiowide.tmp", 0, NULL, MMIO_DELETE);
    open_wide("delete.inside", "mmionone\\a.tmp", 0, NULL, MMIO_DELETE);
    open_wide("delete.folder", ".", 0, NULL, MMIO_DELETE);
    open_wide("delete.empty", "", 0, NULL, MMIO_DELETE);
    open_narrow("narrow.exist.inside", "mmionone\\a.tmp", 0, NULL, MMIO_EXIST);
    open_narrow("narrow.exist.folder", ".", 0, NULL, MMIO_EXIST);
    open_narrow("narrow.exist.empty", "", 0, NULL, MMIO_EXIST);
    open_narrow("narrow.parse.empty", "", 0, NULL, MMIO_PARSE);
    open_narrow("narrow.delete.inside", "mmionone\\a.tmp", 0, NULL, MMIO_DELETE);
    open_narrow("narrow.delete.folder", ".", 0, NULL, MMIO_DELETE);
    open_narrow("narrow.delete.empty", "", 0, NULL, MMIO_DELETE);
    put("mmiowide: end\r\n");
    ExitProcess(42);
}
