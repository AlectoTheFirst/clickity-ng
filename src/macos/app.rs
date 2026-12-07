//! The menu bar app. All code in this module runs on the main thread.

use super::settings::{self, Settings};
use super::{device, tap, Args};
use crate::audio::{self, Audio, Keys, Msg, Options, VOLUME};
use crate::pack;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate,
    NSControlStateValueOff, NSControlStateValueOn, NSImage, NSMenu, NSMenuDelegate, NSMenuItem,
    NSModalResponseOK, NSOpenPanel, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
    NSWorkspace,
};
use objc2_foundation::{
    ns_string, MainThreadMarker, NSArray, NSNotification, NSObject, NSObjectProtocol, NSString,
    NSURL,
};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use objc2_uniform_type_identifiers::UTType;
use std::cell::{OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const VOLUME_STEPS: [u32; 7] = [10, 25, 50, 70, 100, 150, 200];
const INPUT_MONITORING_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent";

struct Menu {
    status: Retained<NSStatusItem>,
    pack: Retained<NSMenuItem>,
    permission: Retained<NSMenuItem>,
    mute: Retained<NSMenuItem>,
    volume: Vec<Retained<NSMenuItem>>,
    login: Retained<NSMenuItem>,
}

struct Ivars {
    audio: Audio,
    /// The key queue while no event tap runs.
    keys: RefCell<Option<Keys>>,
    settings: RefCell<Settings>,
    dir: Option<PathBuf>,
    pack_name: RefCell<Option<String>>,
    /// The pack from the command line.
    start_pack: RefCell<Option<PathBuf>>,
    menu: OnceCell<Menu>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and `Delegate` does
    // not implement `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Delegate;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: NSApplicationDelegate has no safety requirements.
    unsafe impl NSApplicationDelegate for Delegate {
        // SAFETY: The signature matches the protocol method.
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            self.launch();
        }
    }

    // SAFETY: NSMenuDelegate has no safety requirements.
    unsafe impl NSMenuDelegate for Delegate {
        // SAFETY: The signature matches the protocol method.
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, _menu: &NSMenu) {
            self.start_keyboard(false);
            self.update_menu();
        }
    }

    // SAFETY: Each action method takes the sender object and returns nothing.
    impl Delegate {
        #[unsafe(method(choosePack:))]
        fn choose_pack_action(&self, _sender: Option<&AnyObject>) {
            self.choose_pack();
        }

        #[unsafe(method(toggleMute:))]
        fn toggle_mute(&self, _sender: Option<&AnyObject>) {
            self.change_settings(|s| s.muted = !s.muted);
        }

        #[unsafe(method(setVolume:))]
        fn set_volume(&self, sender: &NSMenuItem) {
            let volume = u32::try_from(sender.tag()).unwrap_or(0);
            self.change_settings(|s| {
                s.volume = volume.min(settings::MAX_VOLUME);
                s.muted = false;
            });
        }

        #[unsafe(method(toggleLogin:))]
        fn toggle_login(&self, _sender: Option<&AnyObject>) {
            self.toggle_login_item();
        }

        #[unsafe(method(openInputMonitoring:))]
        fn open_input_monitoring(&self, _sender: Option<&AnyObject>) {
            if let Some(url) = NSURL::URLWithString(&NSString::from_str(INPUT_MONITORING_URL)) {
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker, ivars: Ivars) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        // SAFETY: The signature of the `init` method of NSObject is correct.
        unsafe { msg_send![super(this), init] }
    }

    fn launch(&self) {
        self.build_menu();
        self.apply_volume();
        let from_command_line = self.ivars().start_pack.take();
        let saved = self.ivars().settings.borrow().pack.clone();
        match from_command_line.or(saved) {
            Some(path) => {
                if !self.load_pack(&path) {
                    self.change_settings(|s| s.pack = None);
                }
            }
            None => self.choose_pack(),
        }
        self.start_keyboard(true);
        self.update_menu();
    }

    /// Starts the event tap if it does not run and the app has the Input
    /// Monitoring permission. Without the permission at launch, it shows the
    /// prompt of macOS. macOS shows that prompt only once.
    fn start_keyboard(&self, at_launch: bool) {
        if self.keyboard_runs() {
            return;
        }
        if !tap::has_permission() {
            if at_launch {
                tap::request_permission();
            }
            return;
        }
        let Some(keys) = self.ivars().keys.borrow_mut().take() else {
            return;
        };
        if let Err(keys) = tap::start(keys) {
            *self.ivars().keys.borrow_mut() = Some(keys);
        }
    }

    fn keyboard_runs(&self) -> bool {
        self.ivars().keys.borrow().is_none()
    }

    fn mtm(&self) -> MainThreadMarker {
        MainThreadOnly::mtm(self)
    }

    fn target(&self) -> &AnyObject {
        self
    }

    fn item(&self, title: &str, action: Option<Sel>) -> Retained<NSMenuItem> {
        // SAFETY: Each action is a method of `Delegate` that takes the sender.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(self.mtm()),
                &NSString::from_str(title),
                action,
                ns_string!(""),
            )
        };
        if action.is_some() {
            // SAFETY: The app delegate lives for the whole process.
            unsafe { item.setTarget(Some(self.target())) };
        }
        item
    }

    fn build_menu(&self) {
        let mtm = self.mtm();
        let status =
            NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let menu = NSMenu::new(mtm);
        menu.setDelegate(Some(ProtocolObject::from_ref(self)));

        let pack = self.item("No pack", None);
        let permission = self.item("Allow Input Monitoring…", Some(sel!(openInputMonitoring:)));
        let choose = self.item("Choose pack…", Some(sel!(choosePack:)));
        let mute = self.item("Mute", Some(sel!(toggleMute:)));
        let volume_item = self.item("Volume", None);
        let volume_menu = NSMenu::new(mtm);
        let volume: Vec<_> = VOLUME_STEPS
            .iter()
            .map(|step| {
                let item = self.item(&format!("{step}%"), Some(sel!(setVolume:)));
                item.setTag(*step as isize);
                volume_menu.addItem(&item);
                item
            })
            .collect();
        volume_item.setSubmenu(Some(&volume_menu));
        let login = self.item("Start at login", Some(sel!(toggleLogin:)));
        // SAFETY: `terminate:` is a method of NSApplication, which is in the
        // responder chain when the target is nil.
        let quit = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                ns_string!("Quit Clickity"),
                Some(sel!(terminate:)),
                ns_string!("q"),
            )
        };

        for item in [&pack, &permission] {
            menu.addItem(item);
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        for item in [&choose, &mute, &volume_item, &login] {
            menu.addItem(item);
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&quit);
        status.setMenu(Some(&menu));

        let _ = self.ivars().menu.set(Menu {
            status,
            pack,
            permission,
            mute,
            volume,
            login,
        });
    }

    fn update_menu(&self) {
        let Some(menu) = self.ivars().menu.get() else {
            return;
        };
        let settings = self.ivars().settings.borrow();
        let pack_name = self.ivars().pack_name.borrow();
        let keyboard = self.keyboard_runs();

        menu.pack.setTitle(&NSString::from_str(
            pack_name.as_deref().unwrap_or("No pack"),
        ));
        menu.permission.setHidden(keyboard);
        menu.mute.setState(state(settings.muted));
        for item in &menu.volume {
            let on = !settings.muted && item.tag() == settings.volume as isize;
            item.setState(state(on));
        }
        // SAFETY: `mainAppService` and `status` have no preconditions.
        let login = unsafe { SMAppService::mainAppService().status() };
        menu.login
            .setState(state(login == SMAppServiceStatus::Enabled));

        let symbol = if keyboard && pack_name.is_some() {
            "keyboard"
        } else {
            "exclamationmark.triangle"
        };
        if let Some(button) = menu.status.button(self.mtm()) {
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(symbol),
                Some(ns_string!("Clickity")),
            );
            match image {
                Some(image) => button.setImage(Some(&image)),
                None => button.setTitle(ns_string!("Clickity")),
            }
        }
    }

    fn apply_volume(&self) {
        let volume = self.ivars().settings.borrow().effective_volume();
        VOLUME.store(volume, Ordering::Relaxed);
    }

    fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.ivars().settings.borrow_mut());
        self.apply_volume();
        let saved = match &self.ivars().dir {
            Some(dir) => self.ivars().settings.borrow().save(dir),
            None => Err(std::io::Error::other("HOME is not set")),
        };
        if let Err(error) = saved {
            self.alert("Clickity cannot save its settings", &error.to_string());
        }
        self.update_menu();
    }

    /// Loads the pack at `path` on the main thread. A pack loads in 0.2 s at most.
    fn load_pack(&self, path: &Path) -> bool {
        match pack::load(path) {
            Ok(pack) => {
                *self.ivars().pack_name.borrow_mut() = Some(pack.name.clone());
                self.ivars().audio.send(Msg::Load(Arc::new(pack)));
                if self.ivars().settings.borrow().pack.as_deref() != Some(path) {
                    self.change_settings(|s| s.pack = Some(path.to_path_buf()));
                }
                true
            }
            Err(error) => {
                let info = format!("{}\n\n{error}", path.display());
                self.alert("Clickity cannot load the sound pack", &info);
                false
            }
        }
    }

    fn choose_pack(&self) {
        let mtm = self.mtm();
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(false);
        if let Some(zip) = UTType::typeWithIdentifier(ns_string!("public.zip-archive")) {
            panel.setAllowedContentTypes(&NSArray::from_retained_slice(&[zip]));
        }
        panel.setMessage(Some(ns_string!("Choose a Mechvibes sound pack")));
        NSApplication::sharedApplication(mtm).activate();
        if panel.runModal() == NSModalResponseOK {
            let path = panel.URLs().firstObject().and_then(|url| url.path());
            if let Some(path) = path {
                self.load_pack(Path::new(&path.to_string()));
            }
        }
        self.update_menu();
    }

    fn toggle_login_item(&self) {
        // SAFETY: The SMAppService methods have no preconditions. The main
        // app service is the bundle of this process.
        unsafe {
            let service = SMAppService::mainAppService();
            let result = if service.status() == SMAppServiceStatus::Enabled {
                service.unregisterAndReturnError()
            } else {
                service.registerAndReturnError()
            };
            match result {
                Err(error) => self.alert(
                    "Clickity cannot change the login item",
                    &error.localizedDescription().to_string(),
                ),
                Ok(()) if service.status() == SMAppServiceStatus::RequiresApproval => {
                    SMAppService::openSystemSettingsLoginItems();
                }
                Ok(()) => {}
            }
        }
        self.update_menu();
    }

    fn alert(&self, message: &str, info: &str) {
        let mtm = self.mtm();
        NSApplication::sharedApplication(mtm).activate();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(message));
        alert.setInformativeText(&NSString::from_str(info));
        alert.runModal();
    }
}

fn state(on: bool) -> isize {
    if on {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    }
}

pub fn run(args: Args) {
    let mtm = MainThreadMarker::new().expect("AppKit runs on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let (audio, keys) = audio::start(Options {
        keep_open: true,
        thread_setup: super::set_qos_user_interactive,
    });
    if let Err(error) = device::watch_default_output(audio.clone()) {
        eprintln!("audio: {error}");
    }
    let dir = settings::dir();
    let mut settings = dir.as_deref().map(Settings::load).unwrap_or_default();
    if let Some(volume) = args.volume {
        settings.volume = volume;
    }
    let delegate = Delegate::new(
        mtm,
        Ivars {
            audio,
            keys: RefCell::new(Some(keys)),
            settings: RefCell::new(settings),
            dir,
            pack_name: RefCell::new(None),
            start_pack: RefCell::new(args.pack),
            menu: OnceCell::new(),
        },
    );
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.run();
}

#[cfg(test)]
mod tests {
    use objc2::{sel, ClassType};

    #[test]
    fn delegate_class_has_the_menu_actions() {
        let class = super::Delegate::class();
        let selectors = [
            sel!(applicationDidFinishLaunching:),
            sel!(menuWillOpen:),
            sel!(choosePack:),
            sel!(toggleMute:),
            sel!(setVolume:),
            sel!(toggleLogin:),
            sel!(openInputMonitoring:),
        ];
        for selector in selectors {
            assert!(class.responds_to(selector), "{selector}");
        }
    }
}
