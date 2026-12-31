// The main bundle's nib, made by loadNibNamed:owner:topLevelObjects: (macOS's record
// mac/objc/golden/appkit-nib.stdout, komodaru/kikizake): the outlets go in connection order, then
// awakeFromNib while the window is not yet shown. Declares what it uses; needs no SDK header.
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
+ (instancetype)stringWithUTF8String:(const char *)text;
- (const char *)UTF8String;
@end
@interface NSArray : NSObject
- (NSUInteger)count;
- (id)objectAtIndex:(NSUInteger)index;
@end
@interface NSBundle : NSObject
+ (NSBundle *)mainBundle;
- (BOOL)loadNibNamed:(NSString *)name owner:(id)owner topLevelObjects:(NSArray **)objects;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (BOOL)setActivationPolicy:(NSInteger)policy;
- (id)mainMenu;
@end
@interface NSView : NSObject
- (NSArray *)subviews;
@end
@interface NSWindow : NSObject
- (NSString *)title;
- (NSView *)contentView;
- (BOOL)isVisible;
@end
@interface NSControl : NSView
- (NSString *)stringValue;
- (NSString *)title;
- (NSInteger)state;
- (void)performClick:(id)sender;
@end
@interface NSButton : NSControl
@end
@interface NSTextField : NSControl
@end
@interface NSMenuItem : NSObject
- (NSString *)title;
- (NSString *)keyEquivalent;
- (NSUInteger)keyEquivalentModifierMask;
- (id)submenu;
@end
@interface NSMenu : NSObject
- (NSString *)title;
- (NSArray *)itemArray;
@end

int printf(const char *, ...);

static const char *kind(id object) {
    if ([object class] == [NSTextField class])
        return "NSTextField";
    if ([object class] == [NSButton class])
        return "NSButton";
    if ([object class] == [NSWindow class])
        return "NSWindow";
    return "?";
}

@interface Owner : NSObject {
    NSWindow *window;
    NSControl *field;
}
@end

@implementation Owner
- (void)setWindow:(NSWindow *)value {
    printf("setWindow: %s\n", kind(value));
    window = value;
}
#ifndef NO_FIELD_SETTER
- (void)setField:(NSControl *)value {
    printf("setField: %s \"%s\"\n", kind(value), [[value stringValue] UTF8String]);
    field = value;
}
#endif
- (void)awakeFromNib {
    printf("awakeFromNib window=%d field=%d visible=%d\n", window != 0, field != 0, [window isVisible]);
}
- (void)press:(id)sender {
    printf("press: from %s\n", kind(sender));
}
- (NSWindow *)window {
    return window;
}
- (NSControl *)field {
    return field;
}
@end

static void menu(NSMenu *shown, int depth) {
    printf("%*smenu \"%s\"\n", depth, "", [[shown title] UTF8String]);
    NSArray *items = [shown itemArray];
    for (NSUInteger i = 0; i < [items count]; i++) {
        NSMenuItem *item = [items objectAtIndex:i];
        printf("%*sitem \"%s\" key \"%s\" mask %lu\n", depth, "", [[item title] UTF8String],
            [[item keyEquivalent] UTF8String], [item keyEquivalentModifierMask]);
        if ([item submenu])
            menu([item submenu], depth + 2);
    }
}

int main(void) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:0];
        Owner *owner = [[Owner alloc] init];
        NSArray *top = 0;
        NSString *name = [NSString stringWithUTF8String:"appkit-nib"];
        BOOL made = [[NSBundle mainBundle] loadNibNamed:name owner:owner topLevelObjects:&top];
        printf("made %d objects %lu\n", made, [top count]);
        NSWindow *window = [owner window];
        printf("title \"%s\" visible %d\n", [[window title] UTF8String], [window isVisible]);
        printf("field \"%s\"\n", [[[owner field] stringValue] UTF8String]);
        NSArray *views = [[window contentView] subviews];
        printf("subviews %lu\n", [views count]);
        NSControl *ok = [views objectAtIndex:0];
        NSControl *check = [views objectAtIndex:3];
        printf("button title \"%s\" state %ld\n", [[ok title] UTF8String], [ok state]);
        printf("check title \"%s\" state %ld\n", [[check title] UTF8String], [check state]);
        [ok performClick:0];
        printf("main menu set %d\n", [app mainMenu] != 0);
        if ([app mainMenu])
            menu([app mainMenu], 0);
        NSString *missing = [NSString stringWithUTF8String:"missing"];
        printf("missing %d\n", [[NSBundle mainBundle] loadNibNamed:missing owner:owner topLevelObjects:0]);
    }
    return 0;
}
