//! Loads `VoiceSearch` (java/VoiceSearch.java, compiled to dex by build.rs)
//! from memory, and passes its reports on.

use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};

use jni::objects::{JClass, JObject, JString};
use jni::refs::Global;
use jni::sys::jint;
use jni::{Env, EnvUnowned, NativeMethod, jni_sig, jni_str};

use super::{VoiceEvent, VoiceFailure};
use crate::android_jni::{Java, new_app_object, with_context};

// VoiceSearch's event kinds.
const ASKING: jint = 0;
const READY: jint = 1;
const HEARD: jint = 2;
const ENDED: jint = 3;
const DONE: jint = 4;
const ERROR: jint = 5;
const DENIED: jint = 6;
const UNAVAILABLE: jint = 7;

type Report = Arc<dyn Fn(VoiceEvent) + Send + Sync>;

static REPORT: OnceLock<Report> = OnceLock::new();
/// The `VoiceSearch` instance, made the first time voice search starts.
static HELPER: Mutex<Option<Global<JObject<'static>>>> = Mutex::new(None);

pub fn listen(report: Report) {
    let _ = REPORT.set(report);
}

/// Call `method` (`start`, `stop`, or `cancel`) on the helper, loading it first.
pub fn call(method: &'static str) -> Result<(), String> {
    let mut helper = HELPER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    with_context("voice search", |env, _| {
        if helper.is_none() {
            let made = load(env)?;
            *helper = Some(env.new_global_ref(made)?);
        }
        let Some(instance) = helper.as_ref() else {
            return Ok(());
        };
        let name = match method {
            "start" => jni_str!("start"),
            "stop" => jni_str!("stop"),
            _ => jni_str!("cancel"),
        };
        env.call_method(instance.as_ref(), name, jni_sig!("()V"), &[])?;
        Ok(())
    })
}

/// Load the class, register `event`, and make a `VoiceSearch` for the Activity.
fn load<'j>(env: &mut Env<'j>) -> Java<JObject<'j>> {
    // SAFETY: `event` has the JNI signature this names, for a static method.
    unsafe {
        let event = NativeMethod::from_raw_parts(
            jni_str!("event"),
            jni_str!("(IILjava/lang/String;)V"),
            event as *mut c_void,
        );
        new_app_object(env, "app.music.tv.VoiceSearch", &[event])
    }
}

/// `VoiceSearch.event`, on Android's main thread.
extern "system" fn event<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: jint,
    code: jint,
    text: JString<'local>,
) {
    let text = env
        .with_env(|env| -> jni::errors::Result<String> {
            if text.is_null() {
                Ok(String::new())
            } else {
                text.try_to_string(env)
            }
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
    let event = match kind {
        ASKING => VoiceEvent::Asking,
        READY => VoiceEvent::Ready,
        HEARD => VoiceEvent::Heard(text),
        ENDED => VoiceEvent::Ended,
        DONE => VoiceEvent::Done(text),
        ERROR => VoiceEvent::Failed(VoiceFailure::from_code(code)),
        DENIED => VoiceEvent::Failed(VoiceFailure::Denied),
        UNAVAILABLE => VoiceEvent::Failed(VoiceFailure::Unavailable),
        other => {
            log::warn!("voice: unknown event {other}");
            return;
        }
    };
    if let Some(report) = REPORT.get() {
        report(event);
    }
}
