//! `String.prototype.localeCompare(b)` with no locale/options argument, the way
//! V8 resolves it: an ICU collator for the process's default locale (the OS
//! user locale, e.g. `es-MX`) with default options (usage `sort`, sensitivity
//! `variant` = tertiary strength, no numeric ordering, caseFirst off).
//!
//! Backed by ICU4X (`icu_collator`, CLDR baked data), the Rust implementation
//! of the same UCA + CLDR tailorings V8's ICU4C uses. `MC_LOCALE` overrides the
//! detected locale (the parity harness pins it to Node's resolved locale);
//! an unknown or unparsable locale falls back to the CLDR root collation.

use std::cmp::Ordering;
use std::sync::OnceLock;

use icu_collator::options::CollatorOptions;
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};
use icu_locale_core::Locale;

fn default_locale() -> Option<Locale> {
    let raw = std::env::var("MC_LOCALE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(sys_locale::get_locale)?;
    // POSIX-style values ("es_MX.UTF-8") -> BCP-47 ("es-MX").
    let tag = raw.split('.').next().unwrap_or("").replace('_', "-");
    Locale::try_from_str(&tag).ok()
}

fn collator() -> &'static CollatorBorrowed<'static> {
    static C: OnceLock<CollatorBorrowed<'static>> = OnceLock::new();
    C.get_or_init(|| {
        let prefs = default_locale()
            .map(|l| CollatorPreferences::from(&l))
            .unwrap_or_default();
        Collator::try_new(prefs, CollatorOptions::default())
            .or_else(|_| Collator::try_new(Default::default(), CollatorOptions::default()))
            .expect("root collator from baked data")
    })
}

/// `a.localeCompare(b)` (default locale, default options).
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    collator().compare(a, b)
}

/// `new Intl.Collator(undefined, {numeric: true, sensitivity: 'base'}).compare(a, b)`:
/// natural number order, ignoring case and accents (galleries' file-name order).
pub fn natural_compare(a: &str, b: &str) -> Ordering {
    static C: OnceLock<CollatorBorrowed<'static>> = OnceLock::new();
    C.get_or_init(|| {
        let mut prefs = default_locale()
            .map(|l| CollatorPreferences::from(&l))
            .unwrap_or_default();
        prefs.numeric_ordering = Some(icu_collator::preferences::CollationNumericOrdering::True);
        let mut opts = CollatorOptions::default();
        opts.strength = Some(icu_collator::options::Strength::Primary);
        Collator::try_new(prefs, opts)
            .or_else(|_| {
                let mut root = CollatorPreferences::default();
                root.numeric_ordering = Some(icu_collator::preferences::CollationNumericOrdering::True);
                Collator::try_new(root, opts)
            })
            .expect("root collator from baked data")
    })
    .compare(a, b)
}

/// `a.localeCompare(b, undefined, {sensitivity: 'base'})`: ignores case and
/// accents, no numeric ordering (pinned-meta group tag order).
pub fn base_compare(a: &str, b: &str) -> Ordering {
    static C: OnceLock<CollatorBorrowed<'static>> = OnceLock::new();
    C.get_or_init(|| {
        let prefs = default_locale()
            .map(|l| CollatorPreferences::from(&l))
            .unwrap_or_default();
        let mut opts = CollatorOptions::default();
        opts.strength = Some(icu_collator::options::Strength::Primary);
        Collator::try_new(prefs, opts)
            .or_else(|_| Collator::try_new(Default::default(), opts))
            .expect("root collator from baked data")
    })
    .compare(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Differential-test hook: reads JSON `[a, b]` pairs (one per line) from
    /// `MC_LC_IN` and writes the sign of `locale_compare(a, b)` per line to
    /// `MC_LC_OUT`.
    #[test]
    #[ignore]
    fn lc_dump() {
        let (Ok(inp), Ok(out)) = (std::env::var("MC_LC_IN"), std::env::var("MC_LC_OUT")) else {
            return;
        };
        let text = std::fs::read_to_string(inp).unwrap();
        let mut res = String::new();
        for line in text.lines() {
            let (a, b): (String, String) = serde_json::from_str(line).unwrap();
            let n = match locale_compare(&a, &b) {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            };
            res.push_str(&n.to_string());
            res.push('\n');
        }
        std::fs::write(out, res).unwrap();
    }

    #[test]
    fn basics() {
        assert_eq!(locale_compare("a", "B"), Ordering::Less);
        assert_eq!(locale_compare("é", "f"), Ordering::Less);
        assert_eq!(locale_compare("a", "A"), Ordering::Less);
    }
}
