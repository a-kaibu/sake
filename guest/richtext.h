/*
 * RICHEDIT を元にしたゲストのクラスの縦断シナリオ (guest/richview.c・guest/richja.c) の共通の部分: 今の文書のウィンドウ viewer への
 * メッセージ、文字の長さと上限と変更の印、EM_STREAMIN の呼び返し。derived.h の後に読む。
 */
#ifndef SAKE_GUEST_RICHTEXT_H
#define SAKE_GUEST_RICHTEXT_H

#define WS_VIEWER 0x44210844u
#define EM_SETMODIFY 0x00B9u
#define EM_GETMODIFY 0x00B8u
#define EM_LIMITTEXT 0x00C5u
#define EM_GETLIMITTEXT 0x00D5u
#define EM_EXLIMITTEXT 0x0435u
#define EM_GETEVENTMASK 0x043Bu
#define EM_SETBKGNDCOLOR 0x0443u
#define EM_SETEVENTMASK 0x0445u
#define EM_AUTOURLDETECT 0x045Bu
#define ENM_LINK 0x04000000u
#define WM_UPDATEUISTATE 0x0128u
#define EM_STREAMIN 0x0449u
#define SF_TEXT 1u
#define SF_RTF 2u

typedef DWORD(CALLBACK *EDITSTREAMCALLBACK)(DWORD cookie, unsigned char *buffer, LONG size, LONG *count);

typedef struct {
    DWORD cookie;
    DWORD error;
    EDITSTREAMCALLBACK callback;
} EDITSTREAM;

typedef struct {
    const char *text;
    int length;
    int at;
    int step;
} SOURCE;

static HWND viewer;

static inline void tell(const char *name, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    call_begin(name);
    result = SendMessageA(viewer, msg, wparam, lparam);
    call_end(name, (DWORD)result);
}

static inline void state(const char *name) {
    int saved = logging;
    DWORD length;
    DWORD limit;
    DWORD modified;
    logging = 0;
    length = (DWORD)SendMessageA(viewer, WM_GETTEXTLENGTH, 0, 0);
    limit = (DWORD)SendMessageA(viewer, EM_GETLIMITTEXT, 0, 0);
    modified = (DWORD)SendMessageA(viewer, EM_GETMODIFY, 0, 0);
    logging = saved;
    put(name);
    put_value(" length", length);
    put_value(" limit", limit);
    put_value(" modified", modified);
    put("\r\n");
}

/* 体験版 c02c が RichEdit20A に、作ってから文書を読むまでに送るメッセージ。 */
static inline void prepare_rich20(void) {
    tell("reflected", CN_PARENTNOTIFY, 1, 0);
    tell("settext.null", WM_SETTEXT, 0, 0);
    state("cleared");
    tell("setfont", WM_SETFONT, (WPARAM)GetStockObject(17), 1);
    state("fonted");
    tell("limit.zero", EM_LIMITTEXT, 0, 0);
    state("limited");
    tell("modify.off", EM_SETMODIFY, 0, 0);
    tell("background", EM_SETBKGNDCOLOR, 0, 0xFFFFFF);
    tell("mask", EM_GETEVENTMASK, 0, 0);
    tell("mask.link", EM_SETEVENTMASK, 0, ENM_LINK);
    tell("mask", EM_GETEVENTMASK, 0, 0);
    tell("url", EM_AUTOURLDETECT, 1, 0);
    call_begin("keep");
    call_end("keep", (DWORD)SetWindowPos(viewer, NULL, 0, 0, 0, 0, 0x13u));
    tell("limit.wide", EM_EXLIMITTEXT, 0, 0x7FFFFFFE);
    state("widened");
}

static inline DWORD CALLBACK feed(DWORD cookie, unsigned char *buffer, LONG size, LONG *count) {
    SOURCE *source = (SOURCE *)cookie;
    int i;
    int wanted = size < source->step ? size : source->step;
    for (i = 0; i < wanted && source->at < source->length; i++) {
        buffer[i] = (unsigned char)source->text[source->at++];
    }
    *count = i;
    indent();
    put_value("feed size", (DWORD)size);
    put_value(" given", (DWORD)i);
    put_value(" error", GetLastError());
    put("\r\n");
    return 0;
}

static inline void stream(const char *name, UINT format, const char *text, int step) {
    SOURCE source;
    EDITSTREAM how;
    source.text = text;
    source.at = 0;
    source.step = step;
    for (source.length = 0; text[source.length] != 0; source.length++) {
    }
    how.cookie = (DWORD)&source;
    how.error = 0;
    how.callback = feed;
    tell(name, EM_STREAMIN, format, (LPARAM)&how);
    put_value("stream.error", how.error);
    put("\r\n");
    state(name);
}

#endif
