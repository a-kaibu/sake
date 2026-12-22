#include "wmi.h"
/*
 * WMI を使う間に読み込まれる DLL の縦断シナリオ (体験版 35b2 は WMI の後に EnumProcessModules を呼ぶ)。root\cimv2 への接続は AMSI を
 * 用意し、登録されたマルウェア対策の提供者を読み込む。提供者は機械ごとに違うので、提供者と、提供者が読み込む DLL (PROVIDER) は書かない。
 * apphelp は実機でも走らせるたびに有ったり無かったりするので数えない。
 */

IMPORT BOOL WINAPI EnumProcessModules(HANDLE process, HANDLE *modules, DWORD size, DWORD *needed);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI GetCurrentProcess(void);

static const char *const NAMES[] = {
    "amsi", "bcryptprimitives", "clbcatq", "combase", "fastprox", "gdi32", "gdi32full", "imm32", "kernel.appcore", "msvcp_win",
    "msvcrt", "ole32", "oleaut32", "psapi", "rpcrt4", "ucrtbase", "user32", "uxtheme", "wbemcomn", "wbemprox", "wbemsvc", "win32u",
};
static const char *const PROVIDER[] = {"advapi32", "apphelp", "mpoav", "profapi", "sechost", "userenv", "version"};

static HANDLE modules[400];

static DWORD held(const char *stem, DWORD many) {
    static char file[40];
    HANDLE module;
    DWORD i, found = 0;
    for (i = 0; stem[i]; i++) {
        file[i] = stem[i];
    }
    file[i] = '.';
    file[i + 1] = 'd';
    file[i + 2] = 'l';
    file[i + 3] = 'l';
    file[i + 4] = 0;
    module = GetModuleHandleA(file);
    for (i = 0; i < many; i++) {
        found += module != NULL && modules[i] == module;
    }
    return found;
}

/* 読み込まれている名前の集まりと、一覧の中の名前を知らないものの数。 */
static void stage(const char *name) {
    DWORD needed = 0, many, i, known = 4, count;
    line(name, (DWORD)EnumProcessModules(GetCurrentProcess(), modules, sizeof modules, &needed));
    many = needed / 4u;
    put(" ");
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        count = held(NAMES[i], many);
        if (count != 0) {
            put(" ");
            put(NAMES[i]);
        }
        known += count;
    }
    put("\r\n");
    for (i = 0; i < sizeof PROVIDER / sizeof PROVIDER[0]; i++) {
        known += held(PROVIDER[i], many);
    }
    line("  unknown", many - known);
}

void entry(void) {
    void *locator = NULL, *services = NULL, *rows = NULL, *row = NULL;
    VARIANT value = {0};
    DWORD many = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    stage("start");
    line("initialize", CoInitialize(NULL));
    stage("initialize.modules");
    line("locate", CoCreateInstance(&LOCATOR, NULL, 1, &IID_LOCATOR, &locator));
    stage("locate.modules");
    line("connect", connect(locator, U("\\\\.\\root\\cimv2"), &services));
    stage("connect.modules");
    line("blanket", blanket(services));
    line("instances", instances(services, U("Win32_VideoController"), 0, &rows));
    line("next", next(rows, &row, &many));
    line("get", SLOT(GET, row, ROW_GET)(row, U("PNPDeviceID"), 0, &value, NULL, NULL));
    stage("get.modules");
    VariantClear(&value);
    release(row);
    release(rows);
    release(services);
    release(locator);
    CoUninitialize();
    stage("uninitialize.modules");
    put("wmimods: end\r\n");
    ExitProcess(42);
}
