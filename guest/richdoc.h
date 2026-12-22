/*
 * 体験版 c02c の使用許諾のページの日本語の文書 (932) と、読み込んだ文書を読み戻す共通の部分 (guest/richja.c・guest/rich20ja.c)。
 * richtext.h の後に読む。
 */
#ifndef SAKE_GUEST_RICHDOC_H
#define SAKE_GUEST_RICHDOC_H

IMPORT int WINAPI lstrcmpA(LPCSTR left, LPCSTR right);

/* 932 の文書。 */
static const char DOCUMENT[] =
    "\x81""u\x89\xb4\x82\xc6\x96\x85\x82\xcc\x8d""Z\x93\xe0\x83""v\x83\x8c\x83""C\x81""`\x96\x85"""
    "\x82\xcd\x92""N\x82\xc9\x82\xe0\x93""n\x82\xb3\x82\xc8\x82\xa2\x81""` \x91\xcc\x8c\xb1\x94"""
    "\xc5\x81""v\x82\xc5\x82\xb7\x81""B\r\n"
    "\x83""Q\x81""[\x83\x80\x92\x86\x82\xcc\x82""g\x83""V\x81""[\x83\x93\x82\xf0\x82\xd0\x82\xc6"""
    "\x82\xc2\x82\xbe\x82\xaf\x8a""y\x82\xb5\x82\xde\x82\xb1\x82\xc6\x82\xaa\x82\xc5\x82\xab\x82\xdc"""
    "\x82\xb7\x81""B\r\n"
    "\r\n"
    "\x81\xa6\x92\x8d\x88\xd3\x93""_\r\n"
    "\x83""J\x83""^\x83""J\x83""i \xb6\xc0\xb6\xc5"" ABC \x83\x5c\x95\x5c""\r\n";

static inline void content(const char *name) {
    static char text[512];
    int saved = logging;
    logging = 0;
    put(name);
    put_value(" got", (DWORD)SendMessageA(viewer, WM_GETTEXT, 512, (LPARAM)text));
    put_value(" same", lstrcmpA(text, DOCUMENT) == 0);
    put("\r\n");
    logging = saved;
}

#endif
