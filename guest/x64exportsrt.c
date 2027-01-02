/*
 * [exports.c](exports.c) の書き方で、x64 の bcryptprimitives.dll・userenv.dll・uxtheme.dll・bcrypt.dll・dwmapi.dll・crypt32.dll・wintrust.dll・imagehlp.dll・d2d1.dll・dwrite.dll・ncrypt.dll・psapi.dll・rpcrt4.dll・avrt.dll・sfc.dll・xinput1_3.dll・xinput1_4.dll・xinput9_1_0.dll・hid.dll・winhttp.dll・msvfw32.dll・msdmo.dll・wininet.dll・dnsapi.dll・msimg32.dll・ws2_32.dll・cabinet.dll・windowscodecs.dll・dinput8.dll・d3dcompiler_47.dll・dinput.dll・dbghelp.dll の名前を書くゲスト。
 */
#define EXPORTS_NAME "x64exportsrt"
static const char *const dlls[] = {
    "bcryptprimitives.dll",
    "userenv.dll",
    "uxtheme.dll",
    "bcrypt.dll",
    "dwmapi.dll",
    "crypt32.dll",
    "wintrust.dll",
    "imagehlp.dll",
    "d2d1.dll",
    "dwrite.dll",
    "ncrypt.dll",
    "psapi.dll",
    "rpcrt4.dll",
    "avrt.dll",
    "sfc.dll",
    "xinput1_3.dll",
    "xinput1_4.dll",
    "xinput9_1_0.dll",
    "hid.dll",
    "winhttp.dll",
    "msvfw32.dll",
    "msdmo.dll",
    "wininet.dll",
    "dnsapi.dll",
    "msimg32.dll",
    "ws2_32.dll",
    "cabinet.dll",
    "windowscodecs.dll",
    "dinput8.dll",
    "d3dcompiler_47.dll",
    "dinput.dll",
    "dbghelp.dll",
};
#include "exports.c"
