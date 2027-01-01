//! Short speech policy only; estimates never assert provider billing or playback.
use nai_contracts::workbench::WorkbenchError as Error;
use serde::{Deserialize, Serialize};
pub const SAMPLE_RATE: u32 = 24_000;
pub const MODEL_TEST_DEADLINE_MS: u32 = 45_000;
pub const PREVIEW_DEADLINE_MS: u32 = 15_000;
pub const QWEN_LANGUAGES: &[&str] = &[
    "auto",
    "chinese",
    "english",
    "french",
    "german",
    "italian",
    "japanese",
    "korean",
    "portuguese",
    "russian",
    "spanish",
];
/// How the speech entry point releases synthesized samples to its sink.
/// Configuration selects the preference; the provider's real incrementality
/// decides what can actually be honoured.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// Streaming only for a provider that delivers samples incrementally,
    /// sentence mode otherwise.
    #[default]
    Auto,
    /// Hold until the clip proves it can hold the sentence, retrying collapses.
    Sentence,
    /// Release every sample as it arrives; a short final clip fails explicitly.
    Streaming,
}

/// The resolved release policy for one synthesis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryMode {
    Sentence,
    Streaming,
}

impl Delivery {
    /// Never downgrades an explicit `Streaming` request: a provider without
    /// real incrementality fails instead of pretending to stream.
    pub fn resolve(self, streaming_supported: bool) -> Result<DeliveryMode, Error> {
        match self {
            Delivery::Auto if streaming_supported => Ok(DeliveryMode::Streaming),
            Delivery::Auto | Delivery::Sentence => Ok(DeliveryMode::Sentence),
            Delivery::Streaming if streaming_supported => Ok(DeliveryMode::Streaming),
            Delivery::Streaming => Err(Error::InvalidArgument),
        }
    }

    /// Release policy for a sealed entry: one that buffers the whole clip
    /// before it can play, store or discard anything. Incremental delivery
    /// cannot shorten such an entry, so `Auto` stays sentence-verified there;
    /// an explicit `Streaming` preference cannot be honoured and fails rather
    /// than quietly downgrading.
    pub fn sealed(self) -> Result<DeliveryMode, Error> {
        match self {
            Delivery::Auto | Delivery::Sentence => Ok(DeliveryMode::Sentence),
            Delivery::Streaming => Err(Error::InvalidArgument),
        }
    }
}

pub fn protocol(value: &str) -> Result<&'static str, Error> {
    match value {
        "" | "openai_speech" => Ok("openai_speech"),
        "qwen_local" => Ok("qwen_local"),
        "audiocpp_local" => Ok("audiocpp_local"),
        _ => Err(Error::InvalidArgument),
    }
}
pub fn validate_profile(kind: &str, url: &str, language: &str) -> Result<bool, Error> {
    let local = matches!(protocol(kind)?, "qwen_local" | "audiocpp_local");
    if local {
        let url = url.strip_suffix('/').unwrap_or(url);
        let rest = url
            .strip_prefix("http://127.0.0.1:")
            .or_else(|| url.strip_prefix("http://[::1]:"))
            .ok_or(Error::InvalidArgument)?;
        let (port, path) = rest.split_once('/').ok_or(Error::InvalidArgument)?;
        if path != "v1"
            || port.is_empty()
            || !port.bytes().all(|b| b.is_ascii_digit())
            || !port.parse::<u16>().is_ok_and(|n| n > 0)
            || !QWEN_LANGUAGES.contains(&language)
        {
            return Err(Error::InvalidArgument);
        }
    } else if !language.is_empty() {
        return Err(Error::InvalidArgument);
    }
    Ok(local)
}
/// Ten milliseconds of 24 kHz mono PCM: the unit the speech floor is priced in.
const SAMPLES_PER_TENTH_MS: u64 = (SAMPLE_RATE as u64) / 100;
/// One CJK character is one syllable. Mandarin above 16 characters per second
/// stops being speech (the local provider's own fastest rate is about 80 ms per
/// character), so a shorter clip cannot hold the character it claims.
const CJK_CHARACTER_TENTHS_MS: u64 = 6;
/// Latin text reads at roughly 10 characters per 100 ms before it stops being
/// speech, so one letter only claims the 10 ms unit.
const OTHER_CHARACTER_TENTHS_MS: u64 = 1;
fn cjk(character: char) -> bool {
    matches!(character as u32,
        0x3040..=0x30FF      // kana: one mora per character
        | 0x3400..=0x4DBF    // CJK extension A
        | 0x4E00..=0x9FFF    // CJK unified ideographs
        | 0xAC00..=0xD7AF    // hangul syllables
        | 0xF900..=0xFAFF) // CJK compatibility ideographs
}
/// Shortest clip that could still contain `text`. Only characters that must be
/// voiced count, so punctuation and spaces never inflate the floor.
pub fn minimum_samples(text: &str) -> u64 {
    text.chars()
        .filter(|character| character.is_alphanumeric())
        .map(|character| {
            if cjk(character) {
                CJK_CHARACTER_TENTHS_MS
            } else {
                OTHER_CHARACTER_TENTHS_MS
            }
        })
        .sum::<u64>()
        .saturating_mul(SAMPLES_PER_TENTH_MS)
}
/// A provider that stops early still reports a completed receipt; only the
/// clip length shows the sentence was never said.
pub fn verify_duration(text: &str, samples: u64) -> Result<(), Error> {
    if samples == 0 || samples < minimum_samples(text) {
        return Err(Error::Truncated);
    }
    Ok(())
}
pub const MAX_CHARACTERS: usize = 256;
pub const MAX_AUDIO_BYTES: usize = 1_048_576;
pub const MAX_SAMPLES: usize = SAMPLE_RATE as usize * 20;
pub const MAX_SAMPLES_ANY_RATE: usize = 96_000 * 20;
pub fn characters(text: &str) -> Result<u64, Error> {
    let count = text.chars().count();
    if text.trim().is_empty()
        || text.len() > 1024
        || count > MAX_CHARACTERS
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err(Error::InvalidArgument);
    }
    Ok(count as u64)
}
pub fn estimate(text: &str, minor_per_million: Option<u64>) -> Result<u64, Error> {
    let count = characters(text)?;
    let rate = minor_per_million.ok_or(Error::CapabilityUnavailable)?;
    if rate > 1_000_000_000 {
        return Err(Error::InvalidArgument);
    }
    u64::try_from((u128::from(count) * u128::from(rate)).div_ceil(1_000_000))
        .map_err(|_| Error::ResourceExhausted)
}
/// Unknown price reserves the explicitly approved cap; it never invents a zero estimate.
pub fn reservation(text: &str, rate: Option<u64>, cap: u64) -> Result<u64, Error> {
    characters(text)?;
    if cap == 0 || cap > 1_000_000_000 {
        return Err(Error::InvalidArgument);
    }
    let reserved = match rate {
        Some(rate) => estimate(text, Some(rate))?.max(1),
        None => cap,
    };
    if reserved > cap {
        return Err(Error::ResourceExhausted);
    }
    Ok(reserved)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_unauthenticated_endpoint_has_a_literal_loopback_boundary() {
        for url in ["http://127.0.0.1:8000/v1", "http://[::1]:8000/v1/"] {
            assert_eq!(validate_profile("qwen_local", url, "chinese"), Ok(true));
        }
        for url in [
            "http://localhost:8000/v1",
            "http://example.com:8000/v1",
            "http://127.0.0.1.evil:8000/v1",
            "http://127.0.0.1:0/v1",
            "http://127.0.0.1:65536/v1",
            "http://127.0.0.1:8000/v1?x=1",
            "http://127.0.0.1:8000/v1#x",
            "http://user@127.0.0.1:8000/v1",
            "http://127.0.0.1:8000/other",
            "http://127.0.0.1:8000/v1//",
        ] {
            assert!(
                validate_profile("qwen_local", url, "chinese").is_err(),
                "{url}"
            );
        }
        assert!(validate_profile("qwen_local", "http://127.0.0.1:8000/v1", "unknown").is_err());
        assert!(protocol("unknown").is_err());
        assert_eq!(
            validate_profile("", "https://example.invalid/v1", ""),
            Ok(false)
        );
    }
    #[test]
    fn audiocpp_profile_shares_the_loopback_language_boundary() {
        assert_eq!(protocol("audiocpp_local"), Ok("audiocpp_local"));
        for url in ["http://127.0.0.1:50000/v1", "http://[::1]:50000/v1/"] {
            assert_eq!(validate_profile("audiocpp_local", url, "chinese"), Ok(true));
        }
        for url in [
            "https://127.0.0.1:50000/v1",
            "http://127.0.0.1:50000/inference_zero_shot",
            "http://localhost:50000/v1",
            "http://example.com:50000/v1",
        ] {
            assert!(
                validate_profile("audiocpp_local", url, "chinese").is_err(),
                "{url}"
            );
        }
        assert!(
            validate_profile("audiocpp_local", "http://127.0.0.1:50000/v1", "unknown").is_err()
        );
    }
    #[test]
    fn a_clip_shorter_than_its_text_is_a_truncated_sentence() {
        // Punctuation is not voiced: 9 ideographs at 60 ms each.
        let sentence = "你好，这是数字人直播。";
        assert_eq!(sentence.chars().count(), 11);
        assert_eq!(minimum_samples(sentence), 9 * 6 * 240);
        assert_eq!(verify_duration(sentence, 9 * 6 * 240), Ok(()));
        assert_eq!(
            verify_duration(sentence, 9 * 6 * 240 - 1),
            Err(Error::Truncated)
        );
        // Observed provider collapse: a complete receipt after 0.12 s.
        assert_eq!(verify_duration(sentence, 2_880), Err(Error::Truncated));
        // Latin text is priced per letter, so normal fast speech still passes.
        assert_eq!(minimum_samples("test"), 4 * 240);
        assert_eq!(verify_duration("test", 960), Ok(()));
        assert_eq!(verify_duration("test", 959), Err(Error::Truncated));
        // Silence with no voiced character is still not a finished sentence.
        assert_eq!(verify_duration("…", 0), Err(Error::Truncated));
        assert_eq!(verify_duration("…", 1), Ok(()));
    }
    #[test]
    fn character_estimate_is_bounded_rounded_and_unknown_is_not_free() {
        assert_eq!(characters("中文🙂"), Ok(3));
        assert_eq!(estimate("中文🙂", Some(1)), Ok(1));
        assert_eq!(estimate("中文🙂", Some(0)), Ok(0));
        assert_eq!(estimate("中文", None), Err(Error::CapabilityUnavailable));
        assert!(characters(&"中".repeat(257)).is_err());
        assert!(characters(" ").is_err());
        assert!(characters("bad\0text").is_err());
        assert!(estimate("x", Some(u64::MAX)).is_err());
    }
}

#[cfg(test)]
mod delivery_tests {
    use super::*;
    #[test]
    fn delivery_resolves_from_provider_capability() {
        assert_eq!(Delivery::Auto.resolve(false), Ok(DeliveryMode::Sentence));
        assert_eq!(Delivery::Auto.resolve(true), Ok(DeliveryMode::Streaming));
        assert_eq!(
            Delivery::Sentence.resolve(false),
            Ok(DeliveryMode::Sentence)
        );
        assert_eq!(Delivery::Sentence.resolve(true), Ok(DeliveryMode::Sentence));
        assert_eq!(
            Delivery::Streaming.resolve(false),
            Err(Error::InvalidArgument)
        );
        assert_eq!(
            Delivery::Streaming.resolve(true),
            Ok(DeliveryMode::Streaming)
        );
        assert_eq!(Delivery::default(), Delivery::Auto);
        assert_eq!(
            serde_json::from_str::<Delivery>("\"streaming\"").ok(),
            Some(Delivery::Streaming)
        );
        assert!(serde_json::from_str::<Delivery>("\"block\"").is_err());
    }

    #[test]
    fn sealed_entries_stay_sentence_and_refuse_forced_streaming() {
        assert_eq!(Delivery::Auto.sealed(), Ok(DeliveryMode::Sentence));
        assert_eq!(Delivery::Sentence.sealed(), Ok(DeliveryMode::Sentence));
        assert_eq!(
            Delivery::Streaming.sealed(),
            Err(Error::InvalidArgument)
        );
    }
}

#[cfg(test)]
mod reservation_tests {
    use super::*;
    #[test]
    fn unknown_price_reserves_the_cap_while_confirmed_free_remains_distinct() {
        assert_eq!(reservation("中文", None, 5), Ok(5));
        assert_eq!(reservation("中文", Some(0), 5), Ok(1));
        assert_eq!(reservation("中文", None, 0), Err(Error::InvalidArgument));
        assert_eq!(
            reservation("中文", None, 1_000_000_001),
            Err(Error::InvalidArgument)
        );
        assert_eq!(
            reservation("中文", Some(1_000_000_000), 1),
            Err(Error::ResourceExhausted)
        );
        assert!(reservation(&"中".repeat(257), None, 5).is_err());
    }
}
