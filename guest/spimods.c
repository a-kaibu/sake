/*
 * SystemParametersInfoA と WNetGetUniversalNameA の後に読み込まれている DLL (体験版 9ecf は両方の後に ddraw を名前で読み込む)。
 *
 * 子は、呼ぶ関数の DLL だけを名前で読み込んでから呼ぶ (guest/madeset.h)。lines・work・saver・filter・toggle・sticky は、プロセスで最初の
 * 操作一つだけ (SPI_GETWHEELSCROLLLINES・SPI_GETWORKAREA・SPI_GETSCREENSAVEACTIVE と、キー操作の補助を読む三つ)。every は、sake の
 * 答える読む操作の全てと、読んだ値をそのまま書き戻す操作。network は在る手元のドライブの道筋を UNC の名前にする。made は、最後に
 * 呼んだ関数の答え。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef long HRESULT;
typedef BOOL(WINAPI *SETTINGFN)(DWORD action, DWORD param, void *value, DWORD flags);
typedef DWORD(WINAPI *NETWORKFN)(LPCSTR local, DWORD level, void *buffer, DWORD *size);

#define COUNT_OF(list) (sizeof(list) / sizeof(list)[0])

enum { LINES, WORK, SAVER, FILTER, TOGGLE, STICKY, EVERY, NETWORK };
static const char *const LABELS[] = {"lines", "work", "saver", "filter", "toggle", "sticky", "every", "network"};
#define RELEASES(which) 0
#define ENDING "spimods: end\r\n"

static const char *const NAMES[] = {
    "advapi32.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll", "clbcatq.dll", "combase.dll", "comctl32.dll", "coremessaging.dll",
    "crypt32.dll", "cryptbase.dll", "cscapi.dll", "davclnt.dll", "davhlpr.dll", "devobj.dll", "drprov.dll", "dsreg.dll", "dwmapi.dll", "gdi32.dll",
    "gdi32full.dll", "imm32.dll", "kernel.appcore.dll", "mpr.dll", "msasn1.dll", "msctf.dll", "msvcp_win.dll", "msvcrt.dll", "netapi32.dll",
    "netutils.dll", "ntlanman.dll", "ntmarta.dll", "ole32.dll", "oleaut32.dll", "powrprof.dll", "profapi.dll", "rpcrt4.dll", "samcli.dll",
    "sechost.dll", "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "srvcli.dll", "sspicli.dll", "textinputframework.dll",
    "textshaping.dll", "twinapi.appcore.dll", "ucrtbase.dll", "umpdc.dll", "user32.dll", "uxtheme.dll", "version.dll", "win32u.dll",
    "windows.storage.dll", "winsta.dll", "wintrust.dll", "wintypes.dll", "wkscli.dll", "wldp.dll", "wtsapi32.dll",
};

/* 決まった大きさの値を書く読む操作 (sake の表 guest/spi.golden の get の行と同じ)。 */
static const DWORD PLAIN[] = {
    0x1, 0x3, 0x5, 0xA, 0xE, 0x10, 0x12, 0x16, 0x19, 0x1B, 0x23, 0x26, 0x30, 0x38, 0x44, 0x46, 0x4A, 0x4F, 0x50, 0x53, 0x54, 0x59, 0x5C, 0x5E, 0x5F,
    0x62, 0x64, 0x66, 0x68, 0x6A, 0x6C, 0x6E, 0x70, 0x72, 0x76, 0x78, 0x7A, 0x7C, 0x1000, 0x1002, 0x1004, 0x1006, 0x1008, 0x100A, 0x100C, 0x100E,
    0x1012, 0x1014, 0x1016, 0x1018, 0x101A, 0x101C, 0x101E, 0x1020, 0x1022, 0x1024, 0x1026, 0x103E, 0x1040, 0x1042, 0x1048, 0x2000, 0x2002, 0x2004,
    0x2006, 0x2008, 0x200A, 0x200C, 0x200E, 0x2010, 0x2012, 0x7FFF,
};

/* cbSize で始まる構造を読む操作: 番号、大きさ、書き戻す操作 (無ければ 0)。 */
static const DWORD SIZED[][3] = {{0x32, 24, 0x33}, {0x34, 8, 0x35}, {0x3A, 8, 0x3B}, {0x29, 344, 0}, {0x2B, 20, 0}, {0x2D, 76, 0}, {0x48, 8, 0}};

static SETTINGFN setting(void) {
    return (SETTINGFN)GetProcAddress(LoadLibraryA("user32.dll"), "SystemParametersInfoA");
}

static DWORD value[128];

static BOOL sized(SETTINGFN call, const DWORD row[3]) {
    value[0] = row[1];
    return call(row[0], row[1], value, 0) && (row[2] == 0 || call(row[2], row[1], value, 0));
}

static BOOL every(SETTINGFN call) {
    BOOL ok = call(0x68, 0, value, 0);
    DWORD i;
    for (i = 0; i < COUNT_OF(PLAIN); i++) {
        call(PLAIN[i], 0, value, 0);
    }
    for (i = 0; i < COUNT_OF(SIZED); i++) {
        ok = sized(call, SIZED[i]) && ok;
    }
    ok = call(0x1F, 60, value, 0) && ok;
    return call(0x10, 0, value, 0) && call(0x11, value[0], NULL, 0) && ok;
}

static HRESULT make(DWORD which, void **object) {
    static const DWORD FIRST[] = {0x68, 0x30, 0x10};
    DWORD size = sizeof value;
    (void)object;
    switch (which) {
    case LINES:
    case WORK:
    case SAVER:
        return setting()(FIRST[which], 0, value, 0);
    case FILTER:
    case TOGGLE:
    case STICKY:
        value[0] = SIZED[which - FILTER][1];
        return setting()(SIZED[which - FILTER][0], value[0], value, 0);
    case EVERY:
        return every(setting());
    default:
        return (HRESULT)((NETWORKFN)GetProcAddress(LoadLibraryA("mpr.dll"), "WNetGetUniversalNameA"))("C:\\Windows", 1, value, &size);
    }
}

static void finish(void) {
}

#include "madeset.h"
