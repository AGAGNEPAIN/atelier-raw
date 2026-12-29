//! Le cœur de X Raw Lab sur Android. Les recettes et les commandes de
//! l'appareil sont les fichiers de l'application Mac ; seul le câble change.

// L'application Mac utilise des parties de ces fichiers qu'Android n'a pas.
#![allow(dead_code)]

#[macro_use]
#[path = "../../../src/lang.rs"]
mod lang;
#[path = "../../../src/approx.rs"]
mod approx;
#[path = "../../../src/edit.rs"]
mod edit;
#[path = "../../../src/effects.rs"]
mod effects;
#[path = "../../../src/layer.rs"]
mod layer;
#[path = "../../../src/output.rs"]
mod output;
#[path = "../../../src/raf.rs"]
mod raf;
#[path = "../../../src/recipe.rs"]
mod recipe;
#[path = "../../../src/shot.rs"]
mod shot;

mod api;
mod camera;
mod ptp;

use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JObject, JString, JValue};
use jni::sys::jstring;
use std::cell::RefCell;

/// Le câble USB, tenu par l'objet Kotlin `UsbPipe`.
struct JniPipe<'a, 'local> {
    env: RefCell<&'a mut JNIEnv<'local>>,
    object: &'a JObject<'local>,
}

fn lost() -> String {
    lang::tr("the camera is not responding", "l'appareil ne répond pas").into()
}

impl ptp::Pipe for JniPipe<'_, '_> {
    fn write(&self, data: &[u8]) -> Result<(), String> {
        let mut env = self.env.borrow_mut();
        let sent = env.with_local_frame(8, |env| {
            let bytes = env.byte_array_from_slice(data)?;
            env.call_method(self.object, "write", "([B)Z", &[JValue::Object(&bytes)])?.z()
        });
        match sent {
            Ok(true) => Ok(()),
            _ => {
                let _ = env.exception_clear();
                Err(lost())
            }
        }
    }

    fn read(&self) -> Result<Vec<u8>, String> {
        let mut env = self.env.borrow_mut();
        let got = env.with_local_frame(8, |env| -> jni::errors::Result<Option<Vec<u8>>> {
            let answer = env.call_method(self.object, "read", "()[B", &[])?.l()?;
            if answer.is_null() {
                return Ok(None);
            }
            Ok(Some(env.convert_byte_array(JByteArray::from(answer))?))
        });
        match got {
            Ok(Some(data)) => Ok(data),
            _ => {
                let _ = env.exception_clear();
                Err(lost())
            }
        }
    }
}

/// `Core.call(pipe, demande)` : une demande en JSON, une réponse en JSON.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xrawlab_Core_call<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    pipe: JObject<'local>,
    request: JString<'local>,
) -> jstring {
    let request: String = env.get_string(&request).map(Into::into).unwrap_or_default();
    let answer = {
        let pipe = (!pipe.is_null()).then(|| JniPipe { env: RefCell::new(&mut env), object: &pipe });
        // Une panique ne doit pas traverser vers Java.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| api::handle(pipe.as_ref().map(|p| p as &dyn ptp::Pipe), &request)))
            .unwrap_or_else(|_| Err("internal error".into()))
    };
    let json = match answer {
        Ok(value) => serde_json::json!({ "ok": value }),
        Err(error) => serde_json::json!({ "error": error }),
    };
    env.new_string(json.to_string()).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}
