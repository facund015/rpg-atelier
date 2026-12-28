#[cfg(target_os = "macos")]
mod imp {
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2_foundation::{NSActivityOptions, NSObjectProtocol, NSProcessInfo, NSString};

    pub struct HostActivityGuard {
        token: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    }

    // SAFETY: NSProcessInfo beginActivityWithOptions:reason: and endActivity: are documented
    // thread-safe by Apple, and HostActivityGuard uniquely owns the activity token.
    unsafe impl Send for HostActivityGuard {}

    impl HostActivityGuard {
        pub fn acquire(reason: &str) -> Self {
            let info = NSProcessInfo::processInfo();
            let reason = NSString::from_str(reason);
            let options = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep
                | NSActivityOptions::LatencyCritical;
            let token = info.beginActivityWithOptions_reason(options, &reason);
            Self { token: Some(token) }
        }

        #[cfg(test)]
        pub fn is_active(&self) -> bool {
            self.token.is_some()
        }
    }

    impl Drop for HostActivityGuard {
        fn drop(&mut self) {
            if let Some(token) = self.token.take() {
                let info = NSProcessInfo::processInfo();
                // SAFETY: `token` was returned by `beginActivityWithOptions_reason` and is ended once.
                unsafe {
                    info.endActivity(&token);
                }
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub struct HostActivityGuard {
        #[cfg(test)]
        active: bool,
    }

    impl HostActivityGuard {
        pub fn acquire(_reason: &str) -> Self {
            Self {
                #[cfg(test)]
                active: true,
            }
        }

        #[cfg(test)]
        pub fn is_active(&self) -> bool {
            self.active
        }
    }

    impl Drop for HostActivityGuard {
        fn drop(&mut self) {
            #[cfg(test)]
            {
                self.active = false;
            }
        }
    }
}

pub use imp::HostActivityGuard;

#[cfg(test)]
mod tests {
    use super::HostActivityGuard;

    #[test]
    fn host_activity_guard_acquires_and_releases_cleanly() {
        let guard = HostActivityGuard::acquire("unit test host activity");
        assert!(guard.is_active());
        drop(guard);
    }
}
