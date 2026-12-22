#include "wasapi.h"
/*
 * 音の終端と共有モードの出力を使う間に読み込まれる DLL の縦断シナリオ (体験版 35b2 は音の用意の後に EnumProcessModules を呼ぶ)。
 * apphelp は実機でも走らせるたびに有ったり無かったりするので数えない。
 */

IMPORT BOOL WINAPI EnumProcessModules(HANDLE process, HANDLE *modules, DWORD size, DWORD *needed);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI GetCurrentProcess(void);

static const char *const NAMES[] = {
    "audioses", "bcryptprimitives", "cfgmgr32", "clbcatq", "combase", "devobj", "gdi32", "gdi32full", "imm32", "kernel.appcore",
    "mmdevapi", "msvcp_win", "msvcrt", "ole32", "powrprof", "psapi", "resourcepolicyclient", "rpcrt4", "sechost", "shcore", "ucrtbase",
    "umpdc", "user32", "uxtheme", "win32u",
};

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
    known += held("apphelp", many);
    line("  unknown", many - known);
}

void entry(void) {
    void *enumerator = NULL, *device = NULL, *client = NULL, *render = NULL;
    FORMAT *mix = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("initialize", CoInitialize(NULL));
    stage("initialize.modules");
    line("create", CoCreateInstance(&ENUMERATOR, NULL, 0x17, &IID_ENUMERATOR, &enumerator));
    stage("create.modules");
    line("default", SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, 0, 0, &device));
    stage("default.modules");
    line("activate", SLOT(ACTIVATE, device, DEVICE_ACTIVATE)(device, &IID_CLIENT, 0x17, NULL, &client));
    stage("activate.modules");
    line("mix", SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mix));
    stage("mix.modules");
    line("prepare", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0, 400000, 0, mix, NULL));
    stage("prepare.modules");
    line("service", SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render));
    line("start", SLOT(PLAIN, client, CLIENT_START)(client));
    line("stop", SLOT(PLAIN, client, CLIENT_STOP)(client));
    release(render);
    release(client);
    release(device);
    release(enumerator);
    CoTaskMemFree(mix);
    CoUninitialize();
    stage("uninitialize.modules");
    put("wasapimods: end\r\n");
    ExitProcess(42);
}
