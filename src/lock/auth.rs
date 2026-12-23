//! Unlocking: the password goes to PAM, which says whether it is the user's.

use std::ffi::{CStr, OsStr, OsString};
use std::path::Path;

use nonstick::{
    AuthnFlags, ConversationAdapter, Result as PamResult, Transaction, TransactionBuilder,
};

use crate::config;
use model::lock::Password;

/// The service PAM reads its rules for: one of breve's own if the system has it, else the login
/// rules, which every system has and which other lockers fall back to.
fn service() -> String {
    if let Some(service) = config::get().lock_pam_service.clone() {
        return service;
    }
    let own = ["/etc/pam.d/breve-lock", "/usr/lib/pam.d/breve-lock"];
    match own.iter().any(|path| Path::new(path).exists()) {
        true => "breve-lock".to_owned(),
        false => "login".to_owned(),
    }
}

/// The name of the user running breve, from the password database rather than the environment,
/// which the user's own shell sets and anything can change.
pub(super) fn user_name() -> Option<String> {
    let mut buffer = vec![0u8; 4096];
    // SAFETY: `passwd` is plain old data that `getpwuid_r` fills, with strings it puts in
    // `buffer`, which outlives their reading below.
    unsafe {
        let mut passwd = std::mem::zeroed::<libc::passwd>();
        let mut found = std::ptr::null_mut();
        let status = libc::getpwuid_r(
            libc::getuid(),
            &mut passwd,
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            &mut found,
        );
        (status == 0 && !found.is_null()).then(|| {
            CStr::from_ptr(passwd.pw_name)
                .to_string_lossy()
                .into_owned()
        })
    }
}

struct Answers {
    user: String,
    password: Password,
}

impl ConversationAdapter for Answers {
    fn prompt(&self, _request: impl AsRef<OsStr>) -> PamResult<OsString> {
        Ok(OsString::from(&self.user))
    }

    fn masked_prompt(&self, _request: impl AsRef<OsStr>) -> PamResult<OsString> {
        Ok(OsString::from(self.password.as_str()))
    }

    fn error_msg(&self, message: impl AsRef<OsStr>) {
        eprintln!("breve: pam: {}", message.as_ref().to_string_lossy());
    }

    fn info_msg(&self, _message: impl AsRef<OsStr>) {}
}

/// Whether `password` is the user's. Blocks while PAM takes its time, which a wrong password
/// does on purpose, so it runs on a thread of its own.
pub(super) fn check(password: Password) -> bool {
    let Some(user) = user_name() else {
        eprintln!("breve: no user for uid {}", unsafe { libc::getuid() });
        return false;
    };
    let answers = Answers {
        user: user.clone(),
        password,
    };
    let verdict = TransactionBuilder::new_with_service(service())
        .username(user)
        .build(answers.into_conversation())
        .and_then(|mut transaction| {
            transaction.authenticate(AuthnFlags::empty())?;
            transaction.account_management(AuthnFlags::empty())
        });
    match verdict {
        Ok(()) => true,
        Err(err) => {
            eprintln!("breve: pam refused: {err}");
            false
        }
    }
}
