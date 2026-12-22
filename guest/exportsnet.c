/*
 * 体験版 35b2 (Unity) の使う通信と入力装置とプロセスの DLL の export する名前を書くゲスト。書き方は guest/exports.c と同じ
 * (guest/exports.golden と合わせて GetProcAddress の在る名前の表になる)。
 */
#define EXPORTS_NAME "exportsnet"
static const char *const dlls[] = {
    "ws2_32.dll", "winhttp.dll", "hid.dll", "psapi.dll",
};
#include "exports.c"
