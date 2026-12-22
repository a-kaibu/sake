/*
 * 体験版 2037b2b61478 (Softpal の PAL.dll) が GetProcAddress で探す dinput8.dll の export する名前を書くゲスト。書き方は
 * guest/exports.c と同じ (guest/exports.golden と合わせて GetProcAddress の在る名前の表になる)。
 */
#define EXPORTS_NAME "exportsdi"
static const char *const dlls[] = {
    "dinput8.dll",
};
#include "exports.c"
