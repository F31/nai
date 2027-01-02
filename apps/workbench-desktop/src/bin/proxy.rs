//! Network proxy setting for external requests. Stored under the
//! `workbench.network_proxy` setting row; when enabled, the shell's external
//! HTTP calls (text model requests) go through the configured proxy, while
//! loopback services (local TTS, local models) stay direct.

use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
pub struct State {
    pub enabled: bool,
    #[serde(default)]
    pub url: String,
}

impl State {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.enabled {
            return Ok(());
        }
        let url = self.url.trim();
        if url.is_empty() {
            return Err("PROXY_URL_REQUIRED");
        }
        nai_workbench_host::llm_provider::validate_proxy(url).map_err(|_| "PROXY_URL_INVALID")
    }

    pub fn proxy(&self) -> Option<String> {
        if self.enabled {
            let url = self.url.trim();
            if !url.is_empty() {
                return Some(url.to_owned());
            }
        }
        None
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Read,
    Save { enabled: bool, url: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_state_never_requires_a_url() {
        assert!(
            State {
                enabled: false,
                url: String::new()
            }
            .validate()
            .is_ok()
        );
        assert!(
            State {
                enabled: false,
                url: "ftp://junk".into()
            }
            .validate()
            .is_ok()
        );
        assert!(
            State {
                enabled: false,
                url: String::new()
            }
            .proxy()
            .is_none()
        );
    }

    #[test]
    fn enabled_state_requires_a_valid_http_proxy_url() {
        assert_eq!(
            State {
                enabled: true,
                url: String::new()
            }
            .validate(),
            Err("PROXY_URL_REQUIRED")
        );
        assert_eq!(
            State {
                enabled: true,
                url: "ftp://127.0.0.1:7890".into()
            }
            .validate(),
            Err("PROXY_URL_INVALID")
        );
        assert_eq!(
            State {
                enabled: true,
                url: "not a url".into()
            }
            .validate(),
            Err("PROXY_URL_INVALID")
        );
        assert!(
            State {
                enabled: true,
                url: " http://127.0.0.1:7890 ".into()
            }
            .validate()
            .is_ok()
        );
        assert_eq!(
            State {
                enabled: true,
                url: " http://127.0.0.1:7890 ".into()
            }
            .proxy(),
            Some("http://127.0.0.1:7890".into())
        );
    }
}
