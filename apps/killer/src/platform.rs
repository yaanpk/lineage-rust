//! Things only the phone's system can do: hiding its status and navigation bars (the HUD's
//! padlock) and closing the soft keyboard for good. On a desktop these do nothing.

#[cfg(target_os = "android")]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};

    use jni::objects::{GlobalRef, JClass, JObject, JValue};
    use winit::platform::android::activity::AndroidApp;

    static APP: OnceLock<AndroidApp> = OnceLock::new();
    static CLASS: Mutex<Option<GlobalRef>> = Mutex::new(None);
    static IMMERSIVE: AtomicBool = AtomicBool::new(false);

    /// `dev.killer.Immersive`, compiled from `android/Immersive.java` by the APK workflow.
    /// NativeActivity has no Java of its own, and the bars can only be changed on the UI
    /// thread, which takes a `Runnable`: this small class is that runnable.
    const DEX: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/android/immersive.dex"));

    pub fn set_android_app(app: AndroidApp) {
        let _ = APP.set(app);
    }

    pub fn set_immersive(on: bool) {
        IMMERSIVE.store(on, Ordering::Relaxed);
        match call(on) {
            Ok(()) => log::info!("tela cheia: {}", if on { "travada (barras escondidas)" } else { "solta (barras visíveis)" }),
            Err(error) => log::warn!("tela cheia: {error}"),
        }
    }

    pub fn reapply() {
        set_immersive(IMMERSIVE.load(Ordering::Relaxed));
    }

    pub fn hide_keyboard() {
        if let Some(app) = APP.get() {
            app.hide_soft_input(false);
        }
    }

    fn call(on: bool) -> jni::errors::Result<()> {
        let Some(app) = APP.get() else { return Ok(()) };
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM)? };
        let mut env = vm.attach_current_thread()?;
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
        let result = (|| -> jni::errors::Result<()> {
            let mut cached = CLASS.lock().unwrap_or_else(|poison| poison.into_inner());
            if cached.is_none() {
                let buffer = unsafe { env.new_direct_byte_buffer(DEX.as_ptr() as *mut u8, DEX.len())? };
                let parent = env.call_method(&activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
                let loader = env.new_object(
                    "dalvik/system/InMemoryDexClassLoader",
                    "(Ljava/nio/ByteBuffer;Ljava/lang/ClassLoader;)V",
                    &[JValue::Object(&buffer), JValue::Object(&parent)],
                )?;
                let name = env.new_string("dev.killer.Immersive")?;
                let class = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
                *cached = Some(env.new_global_ref(class)?);
            }
            let Some(class) = cached.as_ref() else { return Ok(()) };
            let class: &JClass = class.as_obj().into();
            env.call_static_method(class, "set", "(Landroid/app/Activity;Z)V", &[JValue::Object(&activity), JValue::Bool(u8::from(on))])?;
            Ok(())
        })();
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        result
    }
}

#[cfg(target_os = "android")]
pub use imp::{hide_keyboard, reapply, set_android_app, set_immersive};

#[cfg(not(target_os = "android"))]
pub fn set_immersive(_on: bool) {}

#[cfg(not(target_os = "android"))]
pub fn reapply() {}

#[cfg(not(target_os = "android"))]
pub fn hide_keyboard() {}
