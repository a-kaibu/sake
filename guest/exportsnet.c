/*
 * 通信と暗号の DLL (ws2_32・wsock32・wininet・winhttp・crypt32・bcrypt) の export する名前を書くゲスト。書き方は guest/exports.c と
 * 同じ (guest/exports.golden と合わせて GetProcAddress の在る名前の表になる)。
 */
#define EXPORTS_NAME "exportsnet"
static const char *const dlls[] = {
    "ws2_32.dll", "wsock32.dll", "wininet.dll", "winhttp.dll", "crypt32.dll", "bcrypt.dll",
};
#include "exports.c"
