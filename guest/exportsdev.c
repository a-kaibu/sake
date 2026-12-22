/*
 * 体験版 35b2 (Unity) の使う入力装置とプロセスの DLL の export する名前を書くゲスト。書き方は guest/exports.c と同じ
 * (guest/exports.golden と合わせて GetProcAddress の在る名前の表になる)。
 */
#define EXPORTS_NAME "exportsdev"
static const char *const dlls[] = {
    "hid.dll", "psapi.dll",
};
#include "exports.c"
