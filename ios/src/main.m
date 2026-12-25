#import <AVFoundation/AVFoundation.h>
#import <UIKit/UIKit.h>
#import <GameController/GameController.h>
#include <execinfo.h>
#include <fcntl.h>
#include <mach/mach.h>
#include <os/proc.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <string.h>
#include <stdlib.h>
#include <unistd.h>
#import "p2ios.h"

static char g_crash_log_path[1024] = {0};
static atomic_int g_memory_warning_flag = 0;

// Read the current hardware state so disconnects also release held inputs.
int p2_ios_input_state(uint8_t *keys, int keyCount, float *axes, uint32_t *buttons) {
    memset(keys, 0, (size_t)keyCount);
    memset(axes, 0, 4 * sizeof(float));
    *buttons = 0;
    int flags = 0;
    if (@available(iOS 14.0, *)) {
        GCKeyboardInput *keyboard = GCKeyboard.coalescedKeyboard.keyboardInput;
        if (keyboard) {
            flags |= 1;
            if (keyboard.isAnyKeyPressed) {
                for (int code = 4; code < keyCount && code <= 231; code++) {
                    keys[code] = [keyboard buttonForKeyCode:(GCKeyCode)code].isPressed ? 1 : 0;
                }
            }
        }
    }
    GCExtendedGamepad *pad = nil;
    for (GCController *controller in GCController.controllers) {
        if (controller.extendedGamepad) { pad = controller.extendedGamepad; break; }
    }
    if (pad) {
        flags |= 2;
        axes[0] = pad.leftThumbstick.xAxis.value;
        axes[1] = pad.leftThumbstick.yAxis.value;
        axes[2] = pad.rightThumbstick.xAxis.value;
        axes[3] = pad.rightThumbstick.yAxis.value;
        GCControllerButtonInput *items[] = {
            pad.buttonA, pad.buttonB, pad.buttonX, pad.buttonY,
            pad.leftShoulder, pad.rightShoulder, pad.buttonOptions, pad.buttonMenu,
            pad.leftThumbstickButton, pad.rightThumbstickButton,
            pad.dpad.up, pad.dpad.down, pad.dpad.left, pad.dpad.right,
            pad.leftTrigger, pad.rightTrigger
        };
        for (int i = 0; i < 16; i++) if (items[i].isPressed) *buttons |= (1u << i);
    }
    return flags;
}

int p2_ios_take_memory_warning(void) {
    return atomic_exchange(&g_memory_warning_flag, 0);
}

void p2_ios_memory_mb(uint64_t *used_mb, uint64_t *avail_mb) {
    uint64_t used = 0;
    task_vm_info_data_t vm_info;
    mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
    if (task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&vm_info, &count) == KERN_SUCCESS) {
        used = vm_info.phys_footprint / (1024ULL * 1024ULL);
    }
    uint64_t avail = (uint64_t)os_proc_available_memory() / (1024ULL * 1024ULL);
    if (used_mb) *used_mb = used;
    if (avail_mb) *avail_mb = avail;
}

static void p2_append_line(const char *line) {
    if (g_crash_log_path[0] == '\0' || !line) return;
    int fd = open(g_crash_log_path, O_WRONLY | O_CREAT | O_APPEND, 0644);
    if (fd >= 0) {
        write(fd, line, strlen(line));
        close(fd);
    }
}

static void p2_signal_handler(int sig) {
    if (g_crash_log_path[0] != '\0') {
        int fd = open(g_crash_log_path, O_WRONLY | O_CREAT | O_APPEND, 0644);
        if (fd >= 0) {
            const char *hdr = "\n=== IOS SIGNAL CRASH ===\n";
            write(fd, hdr, strlen(hdr));
            char buf[64];
            int n = snprintf(buf, sizeof(buf), "signal=%d\n", sig);
            if (n > 0) write(fd, buf, (size_t)n);
            void *frames[64];
            int count = backtrace(frames, 64);
            backtrace_symbols_fd(frames, count, fd);
            const char *ftr = "=== END SIGNAL CRASH ===\n";
            write(fd, ftr, strlen(ftr));
            close(fd);
        }
    }
    signal(sig, SIG_DFL);
    raise(sig);
}

static void p2_exception_handler(NSException *ex) {
    if (g_crash_log_path[0] != '\0') {
        NSString *msg = [NSString stringWithFormat:@"\n=== IOS NSEXCEPTION ===\n%@: %@\n%@\n=== END NSEXCEPTION ===\n",
                         ex.name, ex.reason, ex.callStackSymbols];
        int fd = open(g_crash_log_path, O_WRONLY | O_CREAT | O_APPEND, 0644);
        if (fd >= 0) {
            const char *utf8 = msg.UTF8String;
            if (utf8) write(fd, utf8, strlen(utf8));
            close(fd);
        }
    }
}

static void p2_configure_audio_session(void) {
    AVAudioSession *session = [AVAudioSession sharedInstance];
    [session setCategory:AVAudioSessionCategoryPlayback
             withOptions:AVAudioSessionCategoryOptionMixWithOthers
                   error:nil];
    [session setActive:YES error:nil];
}

static void p2_install_crash_handlers(void) {
    signal(SIGPIPE, SIG_IGN);
    p2_configure_audio_session();
    NSArray<NSString *> *paths = NSSearchPathForDirectoriesInDomains(NSDocumentDirectory, NSUserDomainMask, YES);
    NSString *docs = paths.firstObject;
    if (docs) {
        NSString *logPath = [docs stringByAppendingPathComponent:@"game_log.txt"];
        strncpy(g_crash_log_path, logPath.UTF8String, sizeof(g_crash_log_path) - 1);
        NSString *stderrPath = [docs stringByAppendingPathComponent:@"stderr_log.txt"];
        NSString *prevStderrPath = [docs stringByAppendingPathComponent:@"stderr_log_prev.txt"];
        NSFileManager *fm = [NSFileManager defaultManager];
        if ([fm fileExistsAtPath:stderrPath]) {
            [fm removeItemAtPath:prevStderrPath error:nil];
            [fm moveItemAtPath:stderrPath toPath:prevStderrPath error:nil];
        }
        freopen(stderrPath.UTF8String, "w", stderr);
        setvbuf(stderr, NULL, _IOLBF, 0);
        dup2(fileno(stderr), STDOUT_FILENO);
        setvbuf(stdout, NULL, _IOLBF, 0);
    }
    NSSetUncaughtExceptionHandler(&p2_exception_handler);
    int sigs[] = { SIGABRT, SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGTRAP };
    for (size_t i = 0; i < sizeof(sigs) / sizeof(sigs[0]); i++) {
        signal(sigs[i], p2_signal_handler);
    }
    [[NSNotificationCenter defaultCenter] addObserverForName:UIApplicationDidReceiveMemoryWarningNotification
                                                      object:nil
                                                       queue:nil
                                                  usingBlock:^(NSNotification * _Nonnull note) {
        (void)note;
        atomic_store(&g_memory_warning_flag, 1);
        uint64_t used = 0, avail = 0;
        p2_ios_memory_mb(&used, &avail);
        char buf[128];
        snprintf(buf, sizeof(buf), "=== IOS MEMORY WARNING: used=%lluMB avail=%lluMB ===\n",
                 (unsigned long long)used, (unsigned long long)avail);
        p2_append_line(buf);
    }];
    uint64_t used = 0, avail = 0;
    p2_ios_memory_mb(&used, &avail);
    char buf[128];
    snprintf(buf, sizeof(buf), "=== IOS LAUNCH: used=%lluMB avail=%lluMB ===\n",
             (unsigned long long)used, (unsigned long long)avail);
    p2_append_line(buf);
}

static BOOL p2_is_valid_game_dir(NSString *dir) {
    NSFileManager *fm = [NSFileManager defaultManager];
    NSArray<NSString *> *items = [fm contentsOfDirectoryAtPath:dir error:nil];
    if (!items) return NO;
    BOOL hasSystem = NO;
    BOOL hasMaps = NO;
    for (NSString *name in items) {
        NSString *lower = name.lowercaseString;
        NSString *full = [dir stringByAppendingPathComponent:name];
        BOOL isDir = NO;
        if (![fm fileExistsAtPath:full isDirectory:&isDir] || !isDir) continue;
        if ([lower isEqualToString:@"system"]) hasSystem = YES;
        if ([lower isEqualToString:@"maps"]) hasMaps = YES;
    }
    return hasSystem && hasMaps;
}

static NSString *p2_documents_dir(void) {
    NSArray<NSString *> *paths = NSSearchPathForDirectoriesInDomains(NSDocumentDirectory, NSUserDomainMask, YES);
    return paths.firstObject;
}

static void p2_ensure_placeholder_folder(void) {
    NSString *docs = p2_documents_dir();
    if (!docs) return;
    NSFileManager *fm = [NSFileManager defaultManager];
    NSString *target = [docs stringByAppendingPathComponent:@"Postal2"];
    [fm createDirectoryAtPath:target withIntermediateDirectories:YES attributes:nil error:nil];
    NSString *readme = [target stringByAppendingPathComponent:@"README_PUT_GAME_FILES_HERE.txt"];
    if (![fm fileExistsAtPath:readme]) {
        NSString *text =
            @"Copy your legally owned POSTAL 2 PC/Steam game folders here:\n"
            @"  System/\n"
            @"  Maps/\n"
            @"  Textures/\n"
            @"  Sounds/\n"
            @"  StaticMeshes/\n"
            @"  Animations/\n"
            @"  Music/\n"
            @"  KarmaData/\n\n"
            @"Then close and relaunch the Postal 2 app.\n";
        [text writeToFile:readme atomically:YES encoding:NSUTF8StringEncoding error:nil];
    }
}

static BOOL p2_has_game_data(void) {
    NSString *docs = p2_documents_dir();
    if (!docs) return NO;
    NSArray<NSString *> *candidates = @[
        [docs stringByAppendingPathComponent:@"Postal2"],
        [docs stringByAppendingPathComponent:@"POSTAL2Complete"],
        [docs stringByAppendingPathComponent:@"POSTAL 2"],
        [docs stringByAppendingPathComponent:@"Postal 2"],
        [docs stringByAppendingPathComponent:@"POSTAL2"],
        docs,
    ];
    for (NSString *c in candidates) {
        if (p2_is_valid_game_dir(c)) return YES;
    }
    NSFileManager *fm = [NSFileManager defaultManager];
    for (NSString *entry in [fm contentsOfDirectoryAtPath:docs error:nil]) {
        NSString *full = [docs stringByAppendingPathComponent:entry];
        BOOL isDir = NO;
        if ([fm fileExistsAtPath:full isDirectory:&isDir] && isDir && p2_is_valid_game_dir(full)) {
            return YES;
        }
    }
    return NO;
}

@interface SetupAppDelegate : UIResponder <UIApplicationDelegate>
@property (strong, nonatomic) UIWindow *window;
@end

@implementation SetupAppDelegate

- (BOOL)application:(UIApplication *)application didFinishLaunchingWithOptions:(NSDictionary *)launchOptions {
    p2_ensure_placeholder_folder();

    self.window = [[UIWindow alloc] initWithFrame:[UIScreen mainScreen].bounds];
    UIViewController *vc = [[UIViewController alloc] init];
    vc.view.backgroundColor = [UIColor colorWithRed:0.08 green:0.08 blue:0.10 alpha:1.0];

    UILabel *title = [[UILabel alloc] init];
    title.translatesAutoresizingMaskIntoConstraints = NO;
    title.text = @"POSTAL 2 (iOS Native Port)";
    title.textColor = [UIColor colorWithRed:0.95 green:0.55 blue:0.15 alpha:1.0];
    title.font = [UIFont boldSystemFontOfSize:24.0];
    title.textAlignment = NSTextAlignmentCenter;

    UILabel *body = [[UILabel alloc] init];
    body.translatesAutoresizingMaskIntoConstraints = NO;
    body.numberOfLines = 0;
    body.textColor = [UIColor colorWithWhite:0.92 alpha:1.0];
    body.font = [UIFont systemFontOfSize:16.0];
    body.textAlignment = NSTextAlignmentCenter;
    body.text =
        @"Oyun dosyalari bulunamadi.\n\n"
        @"1. iPhone/iPad 'Dosyalar' (Files) uygulamasini acin.\n"
        @"2. 'iPhone'umda / Postal 2 / Postal2' klasorune gidin.\n"
        @"3. Orijinal PC/Steam POSTAL 2 klasorlerini (System, Maps, Textures, Sounds, StaticMeshes, Animations, Music, KarmaData) buraya kopyalayin.\n"
        @"4. Uygulamayi kapatip yeniden acin.";

    UIStackView *stack = [[UIStackView alloc] initWithArrangedSubviews:@[title, body]];
    stack.translatesAutoresizingMaskIntoConstraints = NO;
    stack.axis = UILayoutConstraintAxisVertical;
    stack.spacing = 18.0;
    stack.alignment = UIStackViewAlignmentFill;

    [vc.view addSubview:stack];
    [NSLayoutConstraint activateConstraints:@[
        [stack.centerYAnchor constraintEqualToAnchor:vc.view.centerYAnchor],
        [stack.leadingAnchor constraintEqualToAnchor:vc.view.safeAreaLayoutGuide.leadingAnchor constant:32.0],
        [stack.trailingAnchor constraintEqualToAnchor:vc.view.safeAreaLayoutGuide.trailingAnchor constant:-32.0],
    ]];

    self.window.rootViewController = vc;
    [self.window makeKeyAndVisible];
    return YES;
}

@end

static NSMutableArray<NSString *> *p2_console_lines;
static BOOL p2_console_showing;

void p2_ios_show_console(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (p2_console_showing) return;
        UIViewController *vc = nil;
        for (UIWindow *window in UIApplication.sharedApplication.windows) {
            if (window.isKeyWindow) { vc = window.rootViewController; break; }
        }
        while (vc.presentedViewController) vc = vc.presentedViewController;
        if (!vc) return;
        p2_console_showing = YES;
        UIAlertController *alert = [UIAlertController alertControllerWithTitle:@"Console"
            message:@"Enter a game command" preferredStyle:UIAlertControllerStyleAlert];
        [alert addTextFieldWithConfigurationHandler:^(UITextField *field) {
            field.placeholder = @"Command";
            field.autocorrectionType = UITextAutocorrectionTypeNo;
            field.autocapitalizationType = UITextAutocapitalizationTypeNone;
        }];
        [alert addAction:[UIAlertAction actionWithTitle:@"Cancel" style:UIAlertActionStyleCancel handler:^(UIAlertAction *action) {
            p2_console_showing = NO;
        }]];
        [alert addAction:[UIAlertAction actionWithTitle:@"Enter" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
            NSString *line = alert.textFields.firstObject.text;
            @synchronized (UIApplication.sharedApplication) {
                if (!p2_console_lines) p2_console_lines = [NSMutableArray array];
                if (line.length) [p2_console_lines addObject:line];
            }
            p2_console_showing = NO;
        }]];
        [vc presentViewController:alert animated:YES completion:^{ [alert.textFields.firstObject becomeFirstResponder]; }];
    });
}

int p2_ios_take_console(char *buffer, int capacity) {
    if (!buffer || capacity < 2) return 0;
    @synchronized (UIApplication.sharedApplication) {
        if (!p2_console_lines.count) return 0;
        NSString *line = p2_console_lines.firstObject;
        [p2_console_lines removeObjectAtIndex:0];
        const char *utf8 = line.UTF8String;
        if (!utf8) return 0;
        snprintf(buffer, capacity, "%s", utf8);
        return (int)strlen(buffer);
    }
}

int main(int argc, char *argv[]) {
    @autoreleasepool {
        // Resolve Bevy's bundled assets from the application bundle on iOS.
        setenv("BEVY_ASSET_ROOT", NSBundle.mainBundle.bundlePath.fileSystemRepresentation, 1);
        p2_install_crash_handlers();
        p2_ensure_placeholder_folder();
        if (p2_has_game_data()) {
            postal2_ios_main();
            return 0;
        }
        return UIApplicationMain(argc, argv, nil, NSStringFromClass([SetupAppDelegate class]));
    }
}
