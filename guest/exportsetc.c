/*
 * COM・暗号・名前の解決・画面の設定などの小さい DLL の export する名前を書くゲスト。書き方は guest/exports.c と同じ
 * (guest/exports.golden と合わせて GetProcAddress の在る名前の表になる。msdmo と olepro32 は guest/exportsdm.c)。
 */
#define EXPORTS_NAME "exportsetc"
static const char *const dlls[] = {
    "rpcrt4.dll", "ncrypt.dll", "dnsapi.dll", "dhcpcsvc.dll", "imagehlp.dll", "dbghelp.dll", "cabinet.dll", "dxva2.dll",
    "powrprof.dll", "secur32.dll", "sensapi.dll", "msimg32.dll", "dwmapi.dll", "pdh.dll", "setupapi.dll",
    "shfolder.dll", "wintrust.dll", "hhctrl.ocx", "bcryptprimitives.dll",
};
#include "exports.c"
