/*
 * windowscodecs.dll の export する名前を書くゲスト。書き方は guest/exports.c と同じ (guest/exports.golden と合わせて GetProcAddress の
 * 在る名前の表になる)。
 */
#define EXPORTS_NAME "exportswic"
static const char *const dlls[] = {
    "windowscodecs.dll",
};
#include "exports.c"
