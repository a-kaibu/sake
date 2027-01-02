// (記録の元と違うのは、作業の置き場所を mkdtemp でなく mkdir で作ることだけ)
// APFS が断る名前 (使えない並びと長すぎる名前) の、呼び出しごとの errno。
typedef unsigned long word;
extern int printf(const char *, ...);
extern int *__error(void);
extern int open(const char *, int, ...);
extern int close(int);
extern int mkdir(const char *, unsigned short);
extern int rmdir(const char *);
extern int chdir(const char *);
extern int unlink(const char *);
extern int rename(const char *, const char *);
extern int link(const char *, const char *);
extern int symlink(const char *, const char *);
extern long readlink(const char *, char *, word);
extern int access(const char *, int);

#define O_WRONLY 1
#define O_CREAT 0x200

static void said(const char *what, long result) {
    printf("%s %ld %d\n", what, result, result < 0 ? *__error() : 0);
}

static void with(const char *label, const char *name) {
    char out[64];
    printf("== %s\n", label);
    said("open", open(name, 0));
    said("access", access(name, 0));
    said("unlink", unlink(name));
    said("rmdir", rmdir(name));
    said("readlink", readlink(name, out, sizeof out));
    said("rename-from", rename(name, "other"));
    said("rename-to", rename("file", name));
    said("link", link("file", name));
    said("symlink", symlink("file", name));
    said("mkdir", mkdir(name, 0755));
    said("create", open(name, O_WRONLY | O_CREAT, 0644));
    said("target", symlink(name, "points"));
    said("through", open("points", 0));
    unlink("points");
    char under[600];
    int length = 0;
    while (name[length]) { under[length] = name[length]; length++; }
    under[length] = '/';
    under[length + 1] = 'x';
    under[length + 2] = 0;
    said("under", open(under, 0));
}

int main(void) {
    static const char place[] = "/private/tmp/errors";
    if (mkdir(place, 0755) || chdir(place)) return 1;
    said("file", close(open("file", O_WRONLY | O_CREAT, 0644)));
    with("byte", "a\xff");
    with("unassigned", "\xcd\xb8");
    static char longer[300];
    for (int i = 0; i < 256; i++) longer[i] = 'a';
    with("long", longer);
    return 0;
}
