// A bundled application started by NSApplicationMain: the nib Info.plist names is made before the
// delegate hears of launching (macOS's record mac/objc/golden/appkit-appmain.stdout, komodaru/kikizake).
// Declares what it uses; needs no SDK header.
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
+ (Class)class;
- (Class)class;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (id)delegate;
- (id)mainMenu;
- (BOOL)isRunning;
- (void)terminate:(id)sender;
@end
@interface NSMenu : NSObject
- (NSString *)title;
@end
@interface NSWindow : NSObject
- (NSString *)title;
- (BOOL)isVisible;
@end
@interface NSNotification : NSObject
- (NSString *)name;
- (id)object;
@end
extern NSApplication *NSApp;

int printf(const char *, ...);
int NSApplicationMain(int argc, const char **argv);

@interface AppDelegate : NSObject {
    NSWindow *window;
}
@end

@implementation AppDelegate
- (instancetype)init {
    self = [super init];
    printf("init NSApp=%d\n", NSApp != 0);
    return self;
}
- (void)setWindow:(NSWindow *)value {
    printf("setWindow: %s delegate=%d\n", [value class] == [NSWindow class] ? "NSWindow" : "?", [NSApp delegate] == self);
    window = value;
}
- (void)heard:(const char *)what {
    printf("%s delegate=%d window=%d visible=%d menu=%d running=%d\n", what, [NSApp delegate] == self, window != 0,
        [window isVisible], [NSApp mainMenu] != 0, [NSApp isRunning]);
}
- (void)awakeFromNib {
    [self heard:"awakeFromNib"];
}
- (void)applicationWillFinishLaunching:(NSNotification *)note {
    printf("%s object=%d\n", [[note name] UTF8String], [note object] == NSApp);
    [self heard:"willFinish"];
}
- (void)applicationDidFinishLaunching:(NSNotification *)note {
    printf("%s object=%d\n", [[note name] UTF8String], [note object] == NSApp);
    [self heard:"didFinish"];
    printf("title \"%s\" menu \"%s\"\n", [[window title] UTF8String], [[[NSApp mainMenu] title] UTF8String]);
    [NSApp terminate:self];
    printf("after terminate:\n");
}
- (void)applicationWillTerminate:(NSNotification *)note {
    printf("%s object=%d\n", [[note name] UTF8String], [note object] == NSApp);
}
@end

int main(int argc, const char **argv) {
    printf("main NSApp=%d\n", NSApp != 0);
    return NSApplicationMain(argc, argv);
}
