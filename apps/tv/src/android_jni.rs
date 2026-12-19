//! Calling Android's Java APIs from Rust over JNI, and loading the app's own
//! two Java classes (`java/`, for the listeners only Java can implement).
//!
//! Every call's pending Java exception is caught, cleared, logged, and
//! returned as an `Err`.

use std::ffi::c_void;
use std::sync::Mutex;

use jni::errors::Error as JniError;
use jni::objects::{JClass, JObject, JValue};
use jni::refs::Global;
use jni::{Env, JavaVM, NativeMethod, jni_sig, jni_str};

/// A JNI failure, or a message of our own.
pub enum Failure {
    Jni(JniError),
    Message(String),
}

impl From<JniError> for Failure {
    fn from(error: JniError) -> Self {
        Self::Jni(error)
    }
}

pub type Java<T> = Result<T, Failure>;

/// Clear a pending Java exception, and describe it (or `error`).
pub fn take_exception(env: &mut Env<'_>, error: Failure) -> String {
    if env.exception_check() {
        // NOTE: exception_catch clears it and keeps its class and message.
        match env.exception_catch() {
            Err(JniError::CaughtJavaException {
                name, msg, stack, ..
            }) => {
                log::error!("java: {name}: {msg}\n{stack}");
                return format!("{name}: {msg}");
            }
            Err(other) => log::error!("java: could not read a Java exception: {other}"),
            Ok(()) => {}
        }
        if env.exception_check() {
            env.exception_describe();
            env.exception_clear();
        }
        return "a Java exception".into();
    }
    match error {
        Failure::Jni(error) => error.to_string(),
        Failure::Message(message) => message,
    }
}

/// How long the calling thread stays attached to the JavaVM.
#[derive(Clone, Copy)]
pub enum Attach {
    /// Detach again afterwards: for threads that call Java once in a while.
    ForScope,
    /// Stay attached until the thread ends: for a thread that calls Java
    /// every second or so, where attaching each time would cost more.
    Permanently,
}

/// Run `work` on this thread, attached to the JavaVM, with the app's
/// Context: its Application, not its Activity (`set_activity`). Never leaves
/// an exception pending.
pub fn with_context<T>(
    what: &str,
    work: impl for<'j> FnOnce(&mut Env<'j>, &JObject<'j>) -> Java<T>,
) -> Result<T, String> {
    with_context_attached(what, Attach::ForScope, work)
}

/// [`with_context`], choosing how long the thread stays attached.
pub fn with_context_attached<T>(
    what: &str,
    attach: Attach,
    work: impl for<'j> FnOnce(&mut Env<'j>, &JObject<'j>) -> Java<T>,
) -> Result<T, String> {
    let android = ndk_context::android_context();
    if android.vm().is_null() || android.context().is_null() {
        return Err(format!("{what}: Android's context is not ready"));
    }
    // SAFETY: android-activity set both from the live VM and its Application
    // (a global reference that lasts as long as the app).
    let vm = unsafe { JavaVM::from_raw(android.vm().cast()) };
    let run = |env: &mut Env<'_>| -> Result<Result<T, String>, JniError> {
        // SAFETY: see above; this borrows the global reference, never deletes it.
        let context = unsafe { JObject::from_raw(env, android.context() as jni::sys::jobject) };
        let result = work(env, &context);
        let pending = env.exception_check();
        Ok(match result {
            Ok(value) if !pending => Ok(value),
            Ok(_) => Err(take_exception(env, Failure::Message("an exception".into()))),
            Err(error) => Err(take_exception(env, error)),
        })
    };
    let outcome = match attach {
        Attach::ForScope => vm.attach_current_thread_for_scope(run),
        Attach::Permanently => vm.attach_current_thread(run),
    };
    match outcome {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(message)) => Err(format!("{what}: {message}")),
        Err(error) => Err(format!("{what}: could not attach to Java: {error}")),
    }
}

/// The app's Activity. `ndk_context` holds the Application instead, and JNI
/// checks no types: Java code handed that as an Activity calls whatever
/// method sits where the Activity's would.
static ACTIVITY: Mutex<Option<Global<JObject<'static>>>> = Mutex::new(None);

/// Note the app's Activity (`AndroidApp::activity_as_ptr`), as it starts.
///
/// # Safety
/// `activity` must be a JNI reference to it that is good for this call.
pub unsafe fn set_activity(activity: *mut c_void) -> Result<(), String> {
    with_context("the Activity", |env, _| {
        // SAFETY: the caller's promise; this borrows it, never deletes it.
        let activity = unsafe { JObject::from_raw(env, activity as jni::sys::jobject) };
        let kept = env.new_global_ref(&activity)?;
        *ACTIVITY.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(kept);
        Ok(())
    })
}

/// The app's Java classes, compiled to dex by build.rs.
const DEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/classes.dex"));

/// Load the app's Java class `name` (`app.music.tv.…`) from memory, register
/// its native `methods`, and make one for the app's Activity.
///
/// # Safety
/// Each of `methods` must have the JNI signature it names, for a static method.
pub unsafe fn new_app_object<'j>(
    env: &mut Env<'j>,
    name: &str,
    methods: &[NativeMethod],
) -> Java<JObject<'j>> {
    let kept = ACTIVITY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(activity) = kept.as_ref() else {
        return Err(Failure::Message("the Activity is not known".into()));
    };
    let parent = env
        .call_method(
            activity.as_ref(),
            jni_str!("getClassLoader"),
            jni_sig!("()Ljava/lang/ClassLoader;"),
            &[],
        )?
        .l()?;
    // SAFETY: DEX is 'static and the class loader only reads it.
    let buffer = unsafe { env.new_direct_byte_buffer(DEX.as_ptr().cast_mut(), DEX.len()) }?;
    let loader = env.new_object(
        jni_str!("dalvik/system/InMemoryDexClassLoader"),
        jni_sig!("(Ljava/nio/ByteBuffer;Ljava/lang/ClassLoader;)V"),
        &[JValue::Object(&buffer), JValue::Object(&parent)],
    )?;
    let name = env.new_string(name)?;
    let class = env
        .call_method(
            &loader,
            jni_str!("loadClass"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
            &[JValue::Object(&name)],
        )?
        .l()?;
    let class = env.cast_local::<JClass>(class)?;
    // SAFETY: the caller's promise.
    unsafe { env.register_native_methods(&class, methods) }?;
    Ok(env.new_object(
        &class,
        jni_sig!("(Landroid/app/Activity;)V"),
        &[JValue::Object(activity.as_ref())],
    )?)
}

/// `Build.VERSION.SDK_INT`: the Android API level.
pub fn sdk_int() -> Result<i32, String> {
    with_context("Build.VERSION.SDK_INT", |env, _| {
        Ok(env
            .get_static_field(
                jni_str!("android/os/Build$VERSION"),
                jni_str!("SDK_INT"),
                jni_sig!("I"),
            )?
            .i()?)
    })
}
