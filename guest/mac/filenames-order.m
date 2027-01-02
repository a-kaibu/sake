// (記録の元と違うのは、作業の置き場所を mkdtemp でなく mkdir で作ることだけ)
// APFS のディレクトリを列挙する順と、返る綴り (ASCII でない名前)。
typedef unsigned long word;
extern int printf(const char *, ...);
extern int open(const char *, int, ...);
extern int close(int);
extern int chdir(const char *);
extern int mkdir(const char *, unsigned short);
extern void *opendir(const char *) __asm("_opendir$INODE64");
struct entry { unsigned long long ino, seek; unsigned short reclen, namlen; unsigned char type; char name[1024]; };
extern struct entry *readdir(void *) __asm("_readdir$INODE64");
extern int closedir(void *);

#define O_WRONLY 1
#define O_CREAT 0x200

static const char *const names[] = {
    "a", "B", "zz", "\xc3\xa9", "E\xcc\x81z", "\xc3\x9f", "sT", "\xef\xac\x81", "\xe3\x81\x8c", "\xe3\x81\x8b\xe3\x82\x99\xe3\x81\x8e",
    "\xe6\x97\xa5\xe6\x9c\xac\xe8\xaa\x9e.txt", "\xe3\x83\x86\xe3\x82\xb9\xe3\x83\x88.md", "\xea\xb0\x80", "\xce\xa3", "\xf0\x9f\x98\x80", "\xf0\x90\x90\x80", "\xc4\xb0", "x\xcc\xa3\xcc\x87", "README.md", "Makefile",
};

int main(void) {
    static const char place[] = "/private/tmp/order";
    if (mkdir(place, 0755) || chdir(place)) return 1;
    for (word i = 0; i < sizeof names / sizeof names[0]; i++) close(open(names[i], O_WRONLY | O_CREAT, 0644));
    void *directory = opendir(".");
    struct entry *entry;
    while ((entry = readdir(directory))) {
        printf("%d %d [", entry->type, entry->namlen);
        for (int i = 0; i < entry->namlen; i++) printf("%02x", (unsigned char)entry->name[i]);
        printf("]\n");
    }
    closedir(directory);
    return 0;
}
