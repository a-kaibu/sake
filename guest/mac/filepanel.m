// The open and save panels the way an application uses them: buttons run a panel and print what it
// answers. The files the panels list are made by the program. Declares what it uses; needs no SDK
// header. What a run panel answers is not recorded on macOS (see docs/measured/mac-appkit.md).
typedef struct { double x, y, width, height; } NSRect;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSString : NSObject
+ (NSString *)stringWithFormat:(NSString *)format, ...;
- (const char *)UTF8String;
@end
@interface NSArray : NSObject
+ (instancetype)arrayWithObjects:(id)first, ...;
- (unsigned long)count;
- (id)objectAtIndex:(unsigned long)index;
- (id)firstObject;
@end
@interface NSURL : NSObject
+ (NSURL *)fileURLWithPath:(NSString *)path;
- (NSString *)path;
@end
@interface NSView : NSObject
- (void)addSubview:(NSView *)view;
@end
@interface NSButton : NSView
- (instancetype)initWithFrame:(NSRect)frame;
- (void)setTitle:(NSString *)title;
- (void)setTarget:(id)target;
- (void)setAction:(SEL)action;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)run;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(unsigned long)style backing:(unsigned long)backing defer:(signed char)flag;
- (NSView *)contentView;
- (void)setIsVisible:(signed char)flag;
@end
@interface NSSavePanel : NSWindow
+ (NSSavePanel *)savePanel;
- (void)setDirectoryURL:(NSURL *)url;
- (void)setAllowedFileTypes:(NSArray *)types;
- (void)setNameFieldStringValue:(NSString *)name;
- (NSString *)nameFieldStringValue;
- (NSURL *)URL;
- (long)runModal;
@end
@interface NSOpenPanel : NSSavePanel
+ (NSOpenPanel *)openPanel;
- (void)setCanChooseFiles:(signed char)flag;
- (void)setCanChooseDirectories:(signed char)flag;
- (void)setAllowsMultipleSelection:(signed char)flag;
- (NSArray *)URLs;
@end
extern NSArray *NSSearchPathForDirectoriesInDomains(unsigned long directory, unsigned long mask, signed char expand);
typedef struct FILE FILE;
extern int printf(const char *, ...);
extern int fflush(void *);
extern int snprintf(char *, unsigned long, const char *, ...);
extern int mkdir(const char *, unsigned short);
extern FILE *fopen(const char *, const char *);
extern int fclose(FILE *);

static NSString *desktop(void) {
    return [NSSearchPathForDirectoriesInDomains(12, 1, 1) firstObject];
}

static void file(const char *name) {
    static char path[256];
    snprintf(path, sizeof path, "%s/%s", [desktop() UTF8String], name);
    fclose(fopen(path, "w"));
}

@interface Window : NSWindow
- (void)open:(id)sender;
- (void)save:(id)sender;
- (void)folder:(id)sender;
@end
@implementation Window
- (void)say:(NSOpenPanel *)panel response:(long)response {
    printf("response %ld urls %lu", response, [[panel URLs] count]);
    for (unsigned long at = 0; at < [[panel URLs] count]; at++)
        printf(" %s", [[(NSURL *)[[panel URLs] objectAtIndex:at] path] UTF8String]);
    printf("\n");
    fflush(0);
}
- (void)open:(id)sender {
    NSOpenPanel *panel = [NSOpenPanel openPanel];
    [panel setAllowedFileTypes:[NSArray arrayWithObjects:@"txt", @"md", (id)0]];
    [panel setAllowsMultipleSelection:1];
    [panel setDirectoryURL:[NSURL fileURLWithPath:desktop()]];
    [self say:panel response:[panel runModal]];
}
- (void)folder:(id)sender {
    NSOpenPanel *panel = [NSOpenPanel openPanel];
    [panel setCanChooseFiles:0];
    [panel setCanChooseDirectories:1];
    [panel setDirectoryURL:[NSURL fileURLWithPath:desktop()]];
    [self say:panel response:[panel runModal]];
}
- (void)save:(id)sender {
    NSSavePanel *panel = [NSSavePanel savePanel];
    [panel setAllowedFileTypes:[NSArray arrayWithObjects:@"txt", @"md", (id)0]];
    [panel setDirectoryURL:[NSURL fileURLWithPath:desktop()]];
    [panel setNameFieldStringValue:@"MyFile"];
    long response = [panel runModal];
    printf("response %ld name %s path %s\n", response, [[panel nameFieldStringValue] UTF8String],
        [panel URL] ? [[[panel URL] path] UTF8String] : "(nil)");
    fflush(0);
}
@end

static void button(NSView *view, Window *window, NSString *title, SEL action) {
    NSButton *made = [[NSButton alloc] initWithFrame:(NSRect){10, 10, 100, 32}];
    [made setTitle:title];
    [made setTarget:window];
    [made setAction:action];
    [view addSubview:made];
}

int main(void) {
    [NSApplication sharedApplication];
    file("a.txt");
    file("b.md");
    file("c.png");
    file(".hidden.txt");
    static char sub[256];
    snprintf(sub, sizeof sub, "%s/sub", [desktop() UTF8String]);
    mkdir(sub, 0755);
    Window *window = [[Window alloc] initWithContentRect:(NSRect){100, 100, 300, 300} styleMask:15 backing:2 defer:0];
    button([window contentView], window, @"Open...", @selector(open:));
    button([window contentView], window, @"Save...", @selector(save:));
    button([window contentView], window, @"Folder...", @selector(folder:));
    [window setIsVisible:1];
    [[NSApplication sharedApplication] run];
    return 0;
}
