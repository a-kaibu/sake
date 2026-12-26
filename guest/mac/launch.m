// An application that leaves by `terminate:` as soon as it has launched: what AppKit answers about
// the shared application and in which order it calls the delegate. Declares what it uses.
typedef long NSInteger;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (BOOL)setActivationPolicy:(NSInteger)policy;
- (void)setDelegate:(id)delegate;
- (void)run;
- (void)terminate:(id)sender;
@end

int printf(const char *, ...);

@interface App : NSObject
@end

@implementation App
- (void)applicationWillFinishLaunching:(id)note {
    printf("will finish launching\n");
}
- (void)applicationDidFinishLaunching:(id)note {
    printf("did finish launching\n");
    [[NSApplication sharedApplication] terminate:0];
    printf("after terminate\n");
}
- (void)applicationWillTerminate:(id)note {
    printf("will terminate\n");
}
@end

int main(void) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        printf("policy %d\n", [app setActivationPolicy:0]);
        printf("same %d\n", app == [NSApplication sharedApplication]);
        App *delegate = [[App alloc] init];
        [app setDelegate:delegate];
        [app run];
    }
    printf("run returned\n");
    return 0;
}
