//! Android entry point and the JNI [`Platform`] (ARCHITECTURE.md § Android bridge).
//!
//! Calls go to the Kotlin `ai.rusttv.launcher.Bridge` object in `android/`: one
//! coarse call per operation, plain types across the boundary. This is the only
//! module with `unsafe` (CLAUDE.md); each block has a `SAFETY:` comment.
#![allow(unsafe_code)]

use android_activity::{AndroidApp, MainEvent, PollEvent};
use jni::objects::{
    GlobalRef, JByteArray, JClass, JIntArray, JObject, JObjectArray, JString, JValue,
};
use jni::{JNIEnv, JavaVM};

mod history;

use rusttv_remote::protocol::{Key, PictureKind, PointerAction, TextEdit, TextField};
use rusttv_remote::settings::Blink;

use crate::model::{App, Category};
use crate::platform::{
    AppEntry, Artwork, Bitmap, Dreams, FormApp, KidsSign, Mail, NasRequest, Pictures, Platform,
    PlatformError, PointerState, UpdateStatus, YoutubeKey,
};
use crate::ui::{Lifecycle, RunOptions, run};

/// Size banners are drawn at: the Leanback banner size (320×180, 16:9).
const BANNER_SIZE: (i32, i32) = (320, 180);

/// Size square icons are drawn at, for apps without a banner.
const ICON_SIZE: i32 = 96;

/// Size icons are drawn at for the phones' tiles (shown at about 64 px on a
/// 3× phone screen).
const PICTURE_ICON_SIZE: i32 = 192;

const BRIDGE_CLASS: &str = "ai.rusttv.launcher.Bridge";

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("RustTV")
            .with_max_level(log::LevelFilter::Info),
    );

    let lifecycle = Lifecycle::default();
    let events = lifecycle.clone();
    let listener = move |event: &PollEvent<'_>| match event {
        PollEvent::Main(MainEvent::Pause) => events.paused(),
        PollEvent::Main(MainEvent::Resume { .. }) => events.resumed(),
        _ => {}
    };
    if let Err(error) = slint::android::init_with_event_listener(app.clone(), listener) {
        log::error!("starting the Slint Android backend failed: {error}");
        return;
    }
    let platform = match AndroidPlatform::new(&app) {
        Ok(platform) => platform,
        Err(error) => {
            log::error!("connecting to the Kotlin bridge failed: {error}");
            return;
        }
    };
    history::start_from_activity(&platform.vm, &activity(&app));
    let language = platform.language();
    let options = RunOptions {
        language,
        right_to_left: false,
        simulated_pause: None,
        order_file: app.internal_data_path().map(|dir| dir.join("order.toml")),
        lifecycle,
        remote_pairing: false,
        remote_port: None,
        no_key_hints: false,
    };
    if let Err(error) = run(platform, options) {
        log::error!("the home screen stopped: {error}");
    }
}

/// [`Platform`] backed by Android's package manager, through the Kotlin bridge.
struct AndroidPlatform {
    app: AndroidApp,
    /// The notices being read off the UI thread ([`Platform::prefetch_notices`]).
    notices: std::sync::Mutex<Option<std::thread::JoinHandle<Result<String, PlatformError>>>>,
    vm: JavaVM,
    /// The `Bridge` class, loaded once through the app's class loader.
    bridge: GlobalRef,
}

impl std::fmt::Debug for AndroidPlatform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AndroidPlatform").finish_non_exhaustive()
    }
}

impl AndroidPlatform {
    fn new(app: &AndroidApp) -> Result<Self, PlatformError> {
        // SAFETY: android-activity guarantees `vm_as_ptr` is the process's valid
        // `JavaVM*` for the lifetime of the app.
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }
            .map_err(|error| PlatformError::call("JavaVM", error.to_string()))?;
        let mut env = vm
            .attach_current_thread_permanently()
            .map_err(|error| PlatformError::call("attach thread", error.to_string()))?;
        let activity = activity(app);
        let bridge = java("load bridge", &mut env, |env| {
            let class = load_class(env, &activity, BRIDGE_CLASS)?;
            env.new_global_ref(class)
        })?;
        Ok(Self {
            app: app.clone(),
            notices: std::sync::Mutex::new(None),
            vm,
            bridge,
        })
    }

    /// The app's language as a BCP 47 tag (`Bridge.language`), or `None` if
    /// the call fails (Slint then picks from the system locale).
    fn language(&self) -> Option<String> {
        self.with_bridge("read language", |env, bridge, activity| {
            let tag = env
                .call_static_method(
                    bridge,
                    "language",
                    "(Landroid/content/Context;)Ljava/lang/String;",
                    &[JValue::Object(activity)],
                )?
                .l()?;
            let tag = JString::from(tag);
            Ok(String::from(env.get_string(&tag)?))
        })
        .inspect_err(|error| log::warn!("reading the language failed: {error}"))
        .ok()
    }

    /// Runs `f` with a JNI env, the bridge class and the activity (a `Context`).
    fn with_bridge<T>(
        &self,
        operation: &'static str,
        f: impl FnOnce(&mut JNIEnv<'_>, &JClass<'_>, &JObject<'_>) -> jni::errors::Result<T>,
    ) -> Result<T, PlatformError> {
        let mut env = self
            .vm
            .attach_current_thread_permanently()
            .map_err(|error| PlatformError::call(operation, error.to_string()))?;
        let activity = activity(&self.app);
        // SAFETY: `bridge` is a live global reference to a `java.lang.Class`
        // (from `loadClass`), held by `self` for as long as this borrow.
        let bridge = unsafe { JClass::from_raw(self.bridge.as_obj().as_raw()) };
        java(operation, &mut env, |env| f(env, &bridge, &activity))
    }

    /// A built-in tile's banner as WebP, through `Bridge.webp`.
    fn builtin_picture(&self, width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
        let argb: Vec<i32> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[r, g, b, a]| i32::from_be_bytes([a, r, g, b]))
            .collect();
        let (width, height) = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
        self.with_bridge("built-in tile picture", |env, bridge, _activity| {
            let pixels = env.new_int_array(width * height)?;
            env.set_int_array_region(&pixels, 0, &argb)?;
            let array = env
                .call_static_method(
                    bridge,
                    "webp",
                    "([III)[B",
                    &[
                        JValue::Object(&pixels),
                        JValue::Int(width),
                        JValue::Int(height),
                    ],
                )?
                .l()?;
            env.convert_byte_array(JByteArray::from(array))
        })
        .map_err(|error| log::warn!("{error}"))
        .ok()
    }

    /// `Bridge.tilePicture`: the app's banner, else its icon, as WebP; a
    /// built-in tile's banner.
    fn picture(&self, id: &str) -> Option<(PictureKind, Vec<u8>)> {
        if let Some((width, height, rgba)) = crate::ui::builtin_banner(id) {
            return Some((
                PictureKind::Banner,
                self.builtin_picture(width, height, rgba)?,
            ));
        }
        let bytes = self
            .with_bridge("tile picture", |env, bridge, activity| {
                let component = env.new_string(id)?;
                let (width, height) = BANNER_SIZE;
                let array = env
                    .call_static_method(
                        bridge,
                        "tilePicture",
                        "(Landroid/content/Context;Ljava/lang/String;III)[B",
                        &[
                            JValue::Object(activity),
                            JValue::Object(&component),
                            JValue::Int(width),
                            JValue::Int(height),
                            JValue::Int(PICTURE_ICON_SIZE),
                        ],
                    )?
                    .l()?;
                if array.is_null() {
                    return Ok(None);
                }
                env.convert_byte_array(JByteArray::from(array)).map(Some)
            })
            .unwrap_or_else(|error| {
                log::warn!("{error}");
                None
            })?;
        let (&kind, webp) = bytes.split_first()?;
        let kind = if kind == 0 {
            PictureKind::Banner
        } else {
            PictureKind::Icon
        };
        Some((kind, webp.to_vec()))
    }

    /// Calls `Bridge.<method>(): Unit`.
    fn call_plain(
        &self,
        operation: &'static str,
        method: &'static str,
    ) -> Result<(), PlatformError> {
        self.with_bridge(operation, |env, bridge, _activity| {
            env.call_static_method(bridge, method, "()V", &[])?;
            Ok(())
        })
    }

    /// Calls `Bridge.<method>(context): Unit`.
    fn call_with_context(
        &self,
        operation: &'static str,
        method: &'static str,
    ) -> Result<(), PlatformError> {
        self.with_bridge(operation, |env, bridge, activity| {
            env.call_static_method(
                bridge,
                method,
                "(Landroid/content/Context;)V",
                &[JValue::Object(activity)],
            )?;
            Ok(())
        })
    }
}

impl Platform for AndroidPlatform {
    fn list_apps(&self) -> Result<Vec<AppEntry>, PlatformError> {
        self.with_bridge("list apps", |env, bridge, activity| {
            let array = env
                .call_static_method(
                    bridge,
                    "listApps",
                    "(Landroid/content/Context;)[Ljava/lang/String;",
                    &[JValue::Object(activity)],
                )?
                .l()?;
            let array = JObjectArray::from(array);
            let count = env.get_array_length(&array)?;
            let mut apps = Vec::new();
            for index in 0..count {
                let item = JString::from(env.get_object_array_element(&array, index)?);
                let text: String = env.get_string(&item)?.into();
                env.delete_local_ref(item)?;
                // "component\nlabel\ncategory\nphone"; the bridge never puts a
                // newline in a component or a label.
                let mut parts = text.splitn(4, '\n');
                let (Some(id), Some(label)) = (parts.next(), parts.next()) else {
                    log::warn!("bridge returned a malformed app entry: {text:?}");
                    continue;
                };
                let category = parts
                    .next()
                    .and_then(|value| value.parse().ok())
                    .map_or(Category::Other, Category::from_android);
                let start_hidden = parts.next() == Some("1");
                // Drawing banners takes ~7 ms per app: they load after the
                // first frame, through `artwork`.
                apps.push(AppEntry {
                    app: App {
                        id: id.to_owned(),
                        label: label.to_owned(),
                        category,
                        start_hidden,
                    },
                    artwork: Artwork::Later,
                });
            }
            Ok(apps)
        })
    }

    fn launch(&mut self, id: &str) -> Result<(), PlatformError> {
        let started = self.with_bridge("launch", |env, bridge, activity| {
            let component = env.new_string(id)?;
            env.call_static_method(
                bridge,
                "launch",
                "(Landroid/content/Context;Ljava/lang/String;)Z",
                &[JValue::Object(activity), JValue::Object(&component)],
            )?
            .z()
        })?;
        if started {
            Ok(())
        } else {
            Err(PlatformError::not_launchable(id))
        }
    }

    fn take_apps_changed(&mut self) -> Result<bool, PlatformError> {
        self.with_bridge("check app changes", |env, bridge, _activity| {
            env.call_static_method(bridge, "takeAppsChanged", "()Z", &[])?
                .z()
        })
    }

    fn artwork(&self, id: &str) -> Result<Artwork, PlatformError> {
        self.with_bridge("load artwork", |env, bridge, activity| {
            artwork(env, bridge, activity, id)
        })
    }

    fn artwork_loaded(&self) {
        let freed = self.with_bridge("free decoded artwork", |env, bridge, _activity| {
            env.call_static_method(bridge, "artworkLoaded", "()V", &[])?;
            Ok(())
        });
        if let Err(error) = freed {
            log::warn!("{error}");
        }
    }

    fn notices(&self) -> Result<String, PlatformError> {
        let prefetched = self
            .notices
            .lock()
            .ok()
            .and_then(|mut handle| handle.take());
        match prefetched.map(std::thread::JoinHandle::join) {
            Some(Ok(result)) => result,
            // Not started, or the reading thread panicked: read here.
            _ => read_notices(&self.app),
        }
    }

    fn prefetch_notices(&self) {
        let Ok(mut handle) = self.notices.lock() else {
            return;
        };
        if handle.is_some() {
            return;
        }
        let app = self.app.clone();
        match std::thread::Builder::new()
            .name("notices".into())
            .spawn(move || read_notices(&app))
        {
            Ok(thread) => *handle = Some(thread),
            Err(error) => log::warn!("reading the notices ahead failed: {error}"),
        }
    }

    fn update_status(&self) -> Result<UpdateStatus, PlatformError> {
        self.with_bridge("read update status", |env, bridge, activity| {
            let text = env
                .call_static_method(
                    bridge,
                    "updateStatus",
                    "(Landroid/content/Context;)Ljava/lang/String;",
                    &[JValue::Object(activity)],
                )?
                .l()?;
            let text: String = env.get_string(&JString::from(text))?.into();
            Ok(UpdateStatus::from_bridge(&text))
        })
    }

    fn check_for_update(&mut self) -> Result<(), PlatformError> {
        self.call_with_context("check for update", "checkForUpdate")
    }

    fn install_update(&mut self) -> Result<(), PlatformError> {
        self.call_with_context("install update", "installUpdate")
    }

    fn set_secure(&mut self, on: bool) {
        let set = self.with_bridge("secure window", |env, bridge, activity| {
            env.call_static_method(
                bridge,
                "setSecure",
                "(Landroid/app/Activity;Z)V",
                &[JValue::Object(activity), JValue::Bool(u8::from(on))],
            )?;
            Ok(())
        });
        if let Err(error) = set {
            log::warn!("{error}");
        }
    }

    fn random_code(&mut self) -> [u32; 4] {
        let code = self.with_bridge("random code", |env, bridge, _activity| {
            let array = JIntArray::from(
                env.call_static_method(bridge, "randomCode", "()[I", &[])?
                    .l()?,
            );
            let mut values = [0_i32; 4];
            env.get_int_array_region(&array, 0, &mut values)?;
            Ok(values.map(|value| u32::try_from(value).unwrap_or(0)))
        });
        // Without the OS source there is no safe code: an all-up code is still
        // valid input, and the failure is logged.
        code.unwrap_or_else(|error| {
            log::warn!("{error}");
            [0; 4]
        })
    }

    fn pictures(&self) -> Option<Pictures> {
        // SAFETY: the same process-wide `JavaVM*` as `self.vm`, valid for the
        // lifetime of the app.
        let vm = unsafe { JavaVM::from_raw(self.vm.get_java_vm_pointer()) }.ok()?;
        let bridge = std::sync::Arc::new(AndroidPlatform {
            app: self.app.clone(),
            notices: std::sync::Mutex::new(None),
            vm,
            bridge: self.bridge.clone(),
        });
        let freeing = std::sync::Arc::clone(&bridge);
        Some(Pictures {
            draw: Box::new(move |id: &str| bridge.picture(id)),
            done: Box::new(move || freeing.artwork_loaded()),
        })
    }

    fn utc_offset_secs(&self) -> i32 {
        self.with_bridge("time zone", |env, bridge, _activity| {
            env.call_static_method(bridge, "utcOffsetSecs", "()I", &[])?
                .i()
        })
        .unwrap_or(0)
    }

    fn uses_24_hours(&self) -> Option<bool> {
        self.with_bridge("clock format", |env, bridge, activity| {
            env.call_static_method(
                bridge,
                "uses24Hours",
                "(Landroid/content/Context;)Z",
                &[JValue::Object(activity)],
            )?
            .z()
        })
        .ok()
    }

    fn pointer_state(&self) -> PointerState {
        self.with_bridge("pointer state", |env, bridge, _activity| {
            let text = env
                .call_static_method(bridge, "pointerState", "()Ljava/lang/String;", &[])?
                .l()?;
            let text: String = env.get_string(&JString::from(text))?.into();
            Ok(PointerState::from_bridge(&text))
        })
        .unwrap_or_else(|error| {
            log::warn!("{error}");
            PointerState::Unavailable
        })
    }

    fn front_app(&self) -> Option<String> {
        self.with_bridge("front app", |env, bridge, _activity| {
            let text = env
                .call_static_method(bridge, "pointerApp", "()Ljava/lang/String;", &[])?
                .l()?;
            let text: String = env.get_string(&JString::from(text))?.into();
            Ok(text)
        })
        .inspect_err(|error| log::warn!("{error}"))
        .ok()
        .filter(|app| !app.is_empty())
    }

    fn front_field(&self) -> Option<TextField> {
        let text = self
            .with_bridge("front field", |env, bridge, _activity| {
                let text = env
                    .call_static_method(bridge, "pointerField", "()Ljava/lang/String;", &[])?
                    .l()?;
                let text: String = env.get_string(&JString::from(text))?.into();
                Ok(text)
            })
            .inspect_err(|error| log::warn!("{error}"))
            .ok()?;
        let (label, value) = text.split_once('\n')?;
        Some(TextField {
            label: label.to_owned(),
            value: value.to_owned(),
        })
    }

    fn pointer_text(&mut self, edit: TextEdit) {
        let (op, text, count) = match edit {
            TextEdit::Insert { text } => (0, text, 0),
            TextEdit::Delete { count } => (1, String::new(), i32::from(count)),
            TextEdit::Submit => (2, String::new(), 0),
        };
        let typed = self.with_bridge("pointer typing", |env, bridge, _activity| {
            let text = env.new_string(text)?;
            env.call_static_method(
                bridge,
                "pointerType",
                "(ILjava/lang/String;I)V",
                &[JValue::Int(op), JValue::Object(&text), JValue::Int(count)],
            )?;
            Ok(())
        });
        if let Err(error) = typed {
            log::warn!("{error}");
        }
    }

    fn hide_tv_keyboard(&mut self, hide: bool) {
        let done = self.with_bridge("tv keyboard", |env, bridge, _activity| {
            env.call_static_method(
                bridge,
                "hideKeyboard",
                "(Z)V",
                &[JValue::Bool(u8::from(hide))],
            )?;
            Ok(())
        });
        if let Err(error) = done {
            log::warn!("{error}");
        }
    }

    fn can_search(&self, app: &str) -> bool {
        self.with_bridge("can search", |env, bridge, activity| {
            let app = env.new_string(app)?;
            env.call_static_method(
                bridge,
                "canSearch",
                "(Landroid/content/Context;Ljava/lang/String;)Z",
                &[JValue::Object(activity), JValue::Object(&app)],
            )?
            .z()
        })
        .inspect_err(|error| log::warn!("{error}"))
        .unwrap_or(false)
    }

    fn search(&mut self, app: &str, query: &str) {
        let searched = self.with_bridge("search", |env, bridge, activity| {
            let app = env.new_string(app)?;
            let query = env.new_string(query)?;
            env.call_static_method(
                bridge,
                "search",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V",
                &[
                    JValue::Object(activity),
                    JValue::Object(&app),
                    JValue::Object(&query),
                ],
            )?;
            Ok(())
        });
        if let Err(error) = searched {
            log::warn!("{error}");
        }
    }

    fn front_app_dpad(&self) -> bool {
        self.with_bridge("front app d-pad", |env, bridge, _activity| {
            env.call_static_method(bridge, "pointerDpad", "()Z", &[])?
                .z()
        })
        .inspect_err(|error| log::warn!("{error}"))
        .unwrap_or(false)
    }

    fn pointer(&mut self, dx: i16, dy: i16, action: PointerAction) {
        let action = match action {
            PointerAction::Move => 0,
            PointerAction::Click => 1,
            PointerAction::Scroll => 2,
        };
        let sent = self.with_bridge("pointer", |env, bridge, _activity| {
            env.call_static_method(
                bridge,
                "pointer",
                "(III)V",
                &[
                    JValue::Int(i32::from(dx)),
                    JValue::Int(i32::from(dy)),
                    JValue::Int(action),
                ],
            )?;
            Ok(())
        });
        if let Err(error) = sent {
            log::warn!("{error}");
        }
    }

    fn pointer_stop(&mut self) {
        let stopped = self.with_bridge("pointer stop", |env, bridge, _activity| {
            env.call_static_method(bridge, "pointerStop", "()V", &[])?;
            Ok(())
        });
        if let Err(error) = stopped {
            log::warn!("{error}");
        }
    }

    fn multicast(&mut self, on: bool) {
        let done = self.with_bridge("multicast lock", |env, bridge, activity| {
            env.call_static_method(
                bridge,
                "multicast",
                "(Landroid/content/Context;Z)V",
                &[JValue::Object(activity), JValue::Bool(u8::from(on))],
            )?;
            Ok(())
        });
        if let Err(error) = done {
            log::warn!("{error}");
        }
    }

    fn pointer_key(&mut self, key: Key) {
        // PointerService.key's codes.
        let code = match key {
            Key::Up => 0,
            Key::Down => 1,
            Key::Left => 2,
            Key::Right => 3,
            Key::Ok => 4,
            Key::Back => 5,
            Key::Home => 6,
            Key::PlayPause => 7,
            Key::Rewind => 8,
            Key::FastForward => 9,
            Key::VolumeUp => 10,
            Key::VolumeDown => 11,
            Key::Mute => 12,
            _ => return,
        };
        let pressed = self.with_bridge("pointer key", |env, bridge, _activity| {
            env.call_static_method(bridge, "pointerKey", "(I)V", &[JValue::Int(code)])?;
            Ok(())
        });
        if let Err(error) = pressed {
            log::warn!("{error}");
        }
    }

    fn go_home(&mut self) {
        let gone = self.with_bridge("go home", |env, bridge, activity| {
            env.call_static_method(
                bridge,
                "goHome",
                "(Landroid/content/Context;)V",
                &[JValue::Object(activity)],
            )?;
            Ok(())
        });
        if let Err(error) = gone {
            log::warn!("{error}");
        }
    }

    fn set_youtube_key(&mut self, key: YoutubeKey) {
        // `YoutubeKey.kt` keeps the same words.
        let does: &str = match &key {
            YoutubeKey::Own => "",
            YoutubeKey::Opens(id) => id.as_str(),
            YoutubeKey::Asks => "ask",
        };
        let set = self.with_bridge("YouTube key", |env, bridge, activity| {
            let does = env.new_string(does)?;
            env.call_static_method(
                bridge,
                "setYoutubeKey",
                "(Landroid/content/Context;Ljava/lang/String;)V",
                &[JValue::Object(activity), JValue::Object(&does)],
            )?;
            Ok(())
        });
        if let Err(error) = set {
            log::warn!("{error}");
        }
    }

    fn youtube_key_known(&self) -> bool {
        self.with_bridge("YouTube key known", |env, bridge, activity| {
            env.call_static_method(
                bridge,
                "youtubeKeyKnown",
                "(Landroid/content/Context;)Z",
                &[JValue::Object(activity)],
            )?
            .z()
        })
        .inspect_err(|error| log::warn!("{error}"))
        .unwrap_or(false)
    }

    fn find_city(&mut self) {
        if let Err(error) = self.call_with_context("find the city", "findCity") {
            log::warn!("{error}");
        }
    }

    fn alarm_changed(&mut self) {
        if let Err(error) = self.call_plain("alarm changed", "alarmChanged") {
            log::warn!("{error}");
        }
    }

    fn alarm_state(&self) -> String {
        self.with_bridge("alarm state", |env, bridge, _activity| {
            let state: JString<'_> = env
                .call_static_method(bridge, "alarmState", "()Ljava/lang/String;", &[])?
                .l()?
                .into();
            Ok(env.get_string(&state)?.into())
        })
        .inspect_err(|error| log::warn!("{error}"))
        .unwrap_or_default()
    }

    fn show_rocket(&mut self) {
        if let Err(error) = self.call_plain("rocket", "showRocket") {
            log::warn!("{error}");
        }
    }

    fn localtube_changed(&mut self) {
        if let Err(error) = self.call_with_context("tell LocalTube TV", "localtubeChanged") {
            log::warn!("{error}");
        }
    }

    fn next_wallpaper(&mut self, kids: bool, source: &str) {
        let asked = self.with_bridge("photo for the background", |env, bridge, activity| {
            let source = env.new_string(source)?;
            env.call_static_method(
                bridge,
                "nextWallpaper",
                "(Landroid/content/Context;ZLjava/lang/String;)V",
                &[
                    JValue::Object(activity),
                    JValue::Bool(u8::from(kids)),
                    JValue::Object(&source),
                ],
            )?;
            Ok(())
        });
        if let Err(error) = asked {
            log::warn!("{error}");
        }
    }

    fn wallpaper_state(&self, kids: bool) -> Option<String> {
        self.with_bridge("state of the background", |env, bridge, _activity| {
            let state: JString<'_> = env
                .call_static_method(
                    bridge,
                    "wallpaperState",
                    "(Z)Ljava/lang/String;",
                    &[JValue::Bool(u8::from(kids))],
                )?
                .l()?
                .into();
            Ok(env.get_string(&state)?.into())
        })
        .inspect_err(|error| log::warn!("{error}"))
        .ok()
    }

    fn form_apps(&self) -> Vec<FormApp> {
        self.with_bridge("apps with settings", |env, bridge, activity| {
            let array = env
                .call_static_method(
                    bridge,
                    "formApps",
                    "(Landroid/content/Context;)[Ljava/lang/String;",
                    &[JValue::Object(activity)],
                )?
                .l()?;
            let array = JObjectArray::from(array);
            let mut apps = Vec::new();
            for index in 0..env.get_array_length(&array)? {
                let item = JString::from(env.get_object_array_element(&array, index)?);
                let text: String = env.get_string(&item)?.into();
                env.delete_local_ref(item)?;
                // The bridge never puts a newline in one of the three.
                let mut parts = text.splitn(3, '\n').map(str::to_owned);
                if let (Some(package), Some(label), Some(certificate)) =
                    (parts.next(), parts.next(), parts.next())
                {
                    apps.push(FormApp {
                        package,
                        label,
                        certificate,
                    });
                }
            }
            Ok(apps)
        })
        .inspect_err(|error| log::warn!("{error}"))
        .unwrap_or_default()
    }

    fn app_form(&self, package: &str) -> Option<String> {
        self.with_bridge("form of an app", |env, bridge, activity| {
            let package = env.new_string(package)?;
            let form = env
                .call_static_method(
                    bridge,
                    "appForm",
                    "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
                    &[JValue::Object(activity), JValue::Object(&package)],
                )?
                .l()?;
            if form.is_null() {
                return Ok(None);
            }
            Ok(Some(env.get_string(&JString::from(form))?.into()))
        })
        .inspect_err(|error| log::warn!("{error}"))
        .ok()
        .flatten()
    }

    fn app_changed(&mut self, package: &str) {
        let told = self.with_bridge("tell an app", |env, bridge, activity| {
            let package = env.new_string(package)?;
            env.call_static_method(
                bridge,
                "appChanged",
                "(Landroid/content/Context;Ljava/lang/String;)V",
                &[JValue::Object(activity), JValue::Object(&package)],
            )?;
            Ok(())
        });
        if let Err(error) = told {
            log::warn!("{error}");
        }
    }

    fn forget_youtube_key(&mut self) {
        if let Err(error) = self.call_with_context("forget YouTube key", "forgetYoutubeKey") {
            log::warn!("{error}");
        }
    }

    fn notice(&mut self, text: &str) {
        let shown = self.with_bridge("pointer notice", |env, bridge, _activity| {
            let text = env.new_string(text)?;
            env.call_static_method(
                bridge,
                "pointerNotice",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&text)],
            )?;
            Ok(())
        });
        if let Err(error) = shown {
            log::warn!("{error}");
        }
    }

    fn kids_sign(&mut self, sign: Option<&KidsSign>) {
        // `PointerService.kidsSign` has the same numbers.
        let none = Blink {
            times: 0,
            seconds: 0,
        };
        let (kind, text, seconds, blink) = match sign {
            None => (0, "", 0, none),
            Some(KidsSign::Lock { red, text, blink }) => {
                (1 + i32::from(*red), text.as_str(), blink.seconds, *blink)
            }
            Some(KidsSign::Countdown { seconds, blink }) => (3, "", *seconds, *blink),
        };
        let int = |value| JValue::Int(i32::try_from(value).unwrap_or(0));
        let shown = self.with_bridge("sign of the kids' time", |env, bridge, _activity| {
            let text = env.new_string(text)?;
            env.call_static_method(
                bridge,
                "kidsSign",
                "(ILjava/lang/String;III)V",
                &[
                    JValue::Int(kind),
                    JValue::Object(&text),
                    int(seconds),
                    int(blink.times),
                    int(blink.seconds),
                ],
            )?;
            Ok(())
        });
        if let Err(error) = shown {
            log::warn!("{error}");
        }
    }

    fn watch_keys(&mut self, on: bool) {
        let watched = self.with_bridge("watch the remote's keys", |env, bridge, _activity| {
            env.call_static_method(bridge, "watchKeys", "(Z)V", &[JValue::Bool(u8::from(on))])?;
            Ok(())
        });
        if let Err(error) = watched {
            log::warn!("{error}");
        }
    }

    fn send_mail(&mut self, mail: &Mail) -> bool {
        self.with_bridge("send a letter", |env, bridge, _activity| {
            let server = env.new_string(&mail.server)?;
            let user = env.new_string(&mail.user)?;
            let password = env.new_string(&mail.password)?;
            let from = env.new_string(&mail.from)?;
            let to = env.new_string(&mail.to)?;
            let message = env.new_string(&mail.message)?;
            env.call_static_method(
                bridge,
                "sendMail",
                "(Ljava/lang/String;ILjava/lang/String;Ljava/lang/String;Ljava/lang/String;\
                 Ljava/lang/String;Ljava/lang/String;)V",
                &[
                    JValue::Object(&server),
                    JValue::Int(i32::from(mail.port)),
                    JValue::Object(&user),
                    JValue::Object(&password),
                    JValue::Object(&from),
                    JValue::Object(&to),
                    JValue::Object(&message),
                ],
            )?;
            Ok(())
        })
        .map_err(|error| log::warn!("{error}"))
        .is_ok()
    }

    fn ask_nas(&mut self, request: &NasRequest) -> bool {
        self.with_bridge("ask the NAS", |env, bridge, _activity| {
            let url = env.new_string(&request.url)?;
            let token = env.new_string(&request.token)?;
            let ca = env.new_string(&request.ca)?;
            let body = env.new_string(&request.body)?;
            env.call_static_method(
                bridge,
                "askNas",
                "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
                &[
                    JValue::Object(&url),
                    JValue::Object(&token),
                    JValue::Object(&ca),
                    JValue::Object(&body),
                ],
            )?;
            Ok(())
        })
        .map_err(|error| log::warn!("{error}"))
        .is_ok()
    }

    fn screen_on(&self) -> bool {
        self.with_bridge("screen state", |env, bridge, activity| {
            env.call_static_method(
                bridge,
                "interactive",
                "(Landroid/content/Context;)Z",
                &[JValue::Object(activity)],
            )?
            .z()
        })
        .unwrap_or_else(|error| {
            log::warn!("{error}");
            true
        })
    }

    fn dreams(&self) -> Option<Dreams> {
        self.with_bridge("screensaver setting", |env, bridge, activity| {
            let text = env
                .call_static_method(
                    bridge,
                    "dreams",
                    "(Landroid/content/Context;)Ljava/lang/String;",
                    &[JValue::Object(activity)],
                )?
                .l()?;
            let components = if text.is_null() {
                None
            } else {
                Some(env.get_string(&JString::from(text))?.into())
            };
            let enabled = env
                .call_static_method(
                    bridge,
                    "dreamsOn",
                    "(Landroid/content/Context;)I",
                    &[JValue::Object(activity)],
                )?
                .i()?;
            let after = env
                .call_static_method(
                    bridge,
                    "dreamsAfter",
                    "(Landroid/content/Context;)I",
                    &[JValue::Object(activity)],
                )?
                .i()?;
            Ok(Dreams {
                components,
                enabled: match enabled {
                    0 => Some(false),
                    1 => Some(true),
                    _ => None,
                },
                // -1: unset or unknown.
                after_ms: u32::try_from(after).ok(),
            })
        })
        .inspect_err(|error| log::warn!("{error}"))
        .ok()
    }

    fn has_screensaver(&self) -> bool {
        true
    }

    fn can_write_dreams(&self) -> bool {
        self.with_bridge("settings permission", |env, bridge, activity| {
            env.call_static_method(
                bridge,
                "canWriteSettings",
                "(Landroid/content/Context;)Z",
                &[JValue::Object(activity)],
            )?
            .z()
        })
        .unwrap_or_else(|error| {
            log::warn!("{error}");
            false
        })
    }

    fn set_dreams(&mut self, components: Option<&str>) -> bool {
        self.with_bridge("screensaver choice", |env, bridge, activity| {
            let value = match components {
                Some(text) => JObject::from(env.new_string(text)?),
                None => JObject::null(),
            };
            env.call_static_method(
                bridge,
                "setDreams",
                "(Landroid/content/Context;Ljava/lang/String;)Z",
                &[JValue::Object(activity), JValue::Object(&value)],
            )?
            .z()
        })
        .unwrap_or_else(|error| {
            log::warn!("{error}");
            false
        })
    }

    fn set_dreams_after(&mut self, millis: u32) -> bool {
        let Ok(millis) = i32::try_from(millis) else {
            return false;
        };
        self.with_bridge("screensaver time", |env, bridge, activity| {
            env.call_static_method(
                bridge,
                "setDreamsAfter",
                "(Landroid/content/Context;I)Z",
                &[JValue::Object(activity), JValue::Int(millis)],
            )?
            .z()
        })
        .unwrap_or_else(|error| {
            log::warn!("{error}");
            false
        })
    }

    fn open_pointer_settings(&mut self) {
        let opened = self.with_bridge("accessibility settings", |env, bridge, activity| {
            env.call_static_method(
                bridge,
                "openAccessibilitySettings",
                "(Landroid/content/Context;)V",
                &[JValue::Object(activity)],
            )?;
            Ok(())
        });
        if let Err(error) = opened {
            log::warn!("{error}");
        }
    }
}

/// `PointerService.nativeChanged()`: the pointer's service went on or off;
/// phones and the RustTV Remote page hear of it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_ai_rusttv_launcher_PointerService_nativeChanged<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
) {
    crate::ui::pointer_changed();
}

/// `PointerService.nativeYoutubeKey()`: the remote's YouTube key while nobody
/// is signed in (PROFILES.md § 11). Returns whether the launcher takes it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_ai_rusttv_launcher_PointerService_nativeYoutubeKey<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jni::sys::jboolean {
    jni::sys::jboolean::from(crate::ui::youtube_key())
}

/// `PointerService.nativeOtherKey()`: a key of the remote that Android doesn't
/// give to RustTV, while the kids' time is up (PROFILES.md § 2c).
#[unsafe(no_mangle)]
pub extern "system" fn Java_ai_rusttv_launcher_PointerService_nativeOtherKey<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
) {
    crate::ui::other_key();
}

/// `Mail.nativeSent()`: how the letter ended (PROFILES.md § 2c).
#[unsafe(no_mangle)]
pub extern "system" fn Java_ai_rusttv_launcher_Mail_nativeSent<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    result: JString<'local>,
) {
    let result = env
        .get_string(&result)
        .map_or_else(|error| format!("connect\n{error}"), String::from);
    crate::ui::mail_sent(result);
}

/// `NasLink.nativeAnswered()`: what the settings service on the NAS answered
/// (NAS_PAGE.md § 2).
#[unsafe(no_mangle)]
pub extern "system" fn Java_ai_rusttv_launcher_NasLink_nativeAnswered<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    result: JString<'local>,
) {
    let result = env
        .get_string(&result)
        .map_or_else(|error| format!("connect\n{error}"), String::from);
    crate::ui::nas_answered(result);
}

/// `LauncherActivity.nativeScreenOff()`: the TV's screen went off; the adult
/// profile closes (PROFILES.md § 1).
#[unsafe(no_mangle)]
pub extern "system" fn Java_ai_rusttv_launcher_LauncherActivity_nativeScreenOff<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
) {
    crate::ui::screen_off();
}

/// `Wallpaper.nativeReady()`: a photo for Home's background came, or didn't
/// (WALLPAPER.md § 3).
#[unsafe(no_mangle)]
pub extern "system" fn Java_ai_rusttv_launcher_Wallpaper_nativeReady<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
) {
    crate::ui::wallpaper_ready();
}

/// The app's banner, else its icon, else nothing.
fn artwork(
    env: &mut JNIEnv<'_>,
    bridge: &JClass<'_>,
    activity: &JObject<'_>,
    id: &str,
) -> jni::errors::Result<Artwork> {
    let component = env.new_string(id)?;
    let (width, height) = BANNER_SIZE;
    let banner = pixels(env, bridge, activity, &component, "banner", width, height)?;
    let artwork = match banner {
        Some(bitmap) => Artwork::Banner(bitmap),
        None => match pixels(
            env, bridge, activity, &component, "icon", ICON_SIZE, ICON_SIZE,
        )? {
            Some(bitmap) => Artwork::Icon(bitmap),
            None => Artwork::Missing,
        },
    };
    env.delete_local_ref(component)?;
    Ok(artwork)
}

/// Calls `Bridge.<method>(context, component, width, height): IntArray?` and
/// converts the ARGB pixels; `None` when the bridge returns null.
fn pixels(
    env: &mut JNIEnv<'_>,
    bridge: &JClass<'_>,
    activity: &JObject<'_>,
    component: &JString<'_>,
    method: &str,
    width: i32,
    height: i32,
) -> jni::errors::Result<Option<Bitmap>> {
    let array = env
        .call_static_method(
            bridge,
            method,
            "(Landroid/content/Context;Ljava/lang/String;II)[I",
            &[
                JValue::Object(activity),
                JValue::Object(component),
                JValue::Int(width),
                JValue::Int(height),
            ],
        )?
        .l()?;
    if array.is_null() {
        return Ok(None);
    }
    let array = JIntArray::from(array);
    // Both sizes are small positive constants.
    let mut argb = vec![0_i32; (width * height) as usize];
    env.get_int_array_region(&array, 0, &mut argb)?;
    env.delete_local_ref(array)?;
    let rgba = argb
        .iter()
        .flat_map(|value| {
            let [a, r, g, b] = value.to_be_bytes();
            [r, g, b, a]
        })
        .collect();
    Ok(Bitmap::new(width as u32, height as u32, rgba))
}

/// Loads one of the app's own classes. `FindClass` on a native thread only
/// sees system classes, so it goes through the activity's class loader.
fn load_class<'local>(
    env: &mut JNIEnv<'local>,
    activity: &JObject<'_>,
    name: &str,
) -> jni::errors::Result<JObject<'local>> {
    let loader = env
        .call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
        .l()?;
    let name = env.new_string(name)?;
    env.call_method(
        &loader,
        "loadClass",
        "(Ljava/lang/String;)Ljava/lang/Class;",
        &[JValue::Object(&name)],
    )?
    .l()
}

/// The activity, usable as an Android `Context`.
/// The licence notices, straight from the APK: a Java String would cost two
/// conversions of the whole ~760 KB text.
fn read_notices(app: &AndroidApp) -> Result<String, PlatformError> {
    let mut asset = app
        .asset_manager()
        .open(c"licenses/THIRD_PARTY_NOTICES.txt")
        .ok_or_else(|| PlatformError::call("load notices", "asset missing"))?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut asset, &mut bytes)
        .map_err(|error| PlatformError::call("load notices", error.to_string()))?;
    String::from_utf8(bytes).map_err(|error| PlatformError::call("load notices", error.to_string()))
}

fn activity(app: &AndroidApp) -> JObject<'static> {
    // SAFETY: android-activity keeps a global reference to the activity for the
    // lifetime of the app; we only borrow it and never delete it.
    unsafe { JObject::from_raw(app.activity_as_ptr().cast()) }
}

/// Runs JNI calls in a local frame (freeing their local references), and turns a
/// pending Java exception into a [`PlatformError`] with its message.
fn java<T>(
    operation: &'static str,
    env: &mut JNIEnv<'_>,
    f: impl FnOnce(&mut JNIEnv<'_>) -> jni::errors::Result<T>,
) -> Result<T, PlatformError> {
    let result = env.with_local_frame(64, |env| f(env));
    result.map_err(|error| {
        let message = match error {
            jni::errors::Error::JavaException => java_exception(env),
            other => other.to_string(),
        };
        PlatformError::call(operation, message)
    })
}

/// Clears the pending Java exception and returns its `toString()`.
fn java_exception(env: &mut JNIEnv<'_>) -> String {
    let Ok(throwable) = env.exception_occurred() else {
        return "Java exception".to_owned();
    };
    // Must be cleared before any other JNI call.
    let _ = env.exception_clear();
    env.call_method(&throwable, "toString", "()Ljava/lang/String;", &[])
        .and_then(|value| value.l())
        .and_then(|text| env.get_string(&JString::from(text)).map(String::from))
        .unwrap_or_else(|_| "Java exception".to_owned())
}
