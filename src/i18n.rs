//! Compile-time locale tables generated from `locales/*.json` by `build.rs`.
use std::sync::atomic::{AtomicUsize, Ordering};

include!(concat!(env!("OUT_DIR"), "/i18n_generated.rs"));

static CURRENT: AtomicUsize = AtomicUsize::new(0);

#[inline]
pub fn t(key: Key) -> &'static str {
    LOCALES[CURRENT.load(Ordering::Relaxed)].strings[key as usize]
}

pub fn fmt(key: Key, vars: &[(&str, &str)]) -> String {
    let mut text = t(key).to_owned();
    for (name, value) in vars {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

pub fn locales() -> &'static [Locale] {
    LOCALES
}

pub fn current_code() -> &'static str {
    LOCALES[CURRENT.load(Ordering::Relaxed)].code
}

pub fn resolve_index(code: &str) -> Option<usize> {
    let normalized = code.trim().replace('_', "-");
    if normalized.is_empty()
        || normalized.eq_ignore_ascii_case("auto")
        || normalized.eq_ignore_ascii_case("system")
    {
        return None;
    }
    if let Some(index) = LOCALES
        .iter()
        .position(|l| l.code.eq_ignore_ascii_case(&normalized))
    {
        return Some(index);
    }
    let primary = normalized.split('-').next().unwrap_or(&normalized);
    LOCALES.iter().position(|l| {
        l.code
            .split('-')
            .next()
            .unwrap_or(l.code)
            .eq_ignore_ascii_case(primary)
    })
}

pub fn resolve(
    preferred: &str,
    host: Option<&str>,
    cli: Option<&str>,
    system: Option<&str>,
) -> usize {
    let pref = preferred.trim();
    if !pref.is_empty() && !pref.eq_ignore_ascii_case("auto") {
        if pref.eq_ignore_ascii_case("system") {
            return system.and_then(resolve_index).unwrap_or(0);
        }
        return resolve_index(pref).unwrap_or(0);
    }
    host.and_then(resolve_index)
        .or_else(|| cli.and_then(resolve_index))
        .or_else(|| system.and_then(resolve_index))
        .unwrap_or(0)
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
}

pub fn system_locale() -> Option<String> {
    let mut buf = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    (len > 1).then(|| String::from_utf16_lossy(&buf[..(len - 1) as usize]))
}

pub fn apply(preferred: &str, host: Option<&str>, cli: Option<&str>) {
    let system = system_locale();
    CURRENT.store(
        resolve(preferred, host, cli, system.as_deref()),
        Ordering::Relaxed,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::{BTreeMap, BTreeSet},
        fs,
        path::Path,
    };

    fn placeholders(text: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            rest = &rest[start + 1..];
            if let Some(end) = rest.find('}') {
                out.insert(rest[..end].to_owned());
                rest = &rest[end + 1..];
            } else {
                break;
            }
        }
        out
    }

    #[test]
    fn locale_files_are_valid_and_consistent() {
        let dir = Path::new("locales");
        let mut files = Vec::new();
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                files.push(path);
            }
        }
        assert!(files.iter().any(|p| p.file_stem() == Some("en".as_ref())));
        let en: BTreeMap<String, String> =
            serde_json::from_str(&fs::read_to_string(dir.join("en.json")).unwrap()).unwrap();
        let en_keys: BTreeSet<&String> = en.keys().filter(|k| !k.starts_with("_meta.")).collect();

        for path in files {
            let code = path.file_stem().unwrap().to_str().unwrap();
            let raw = fs::read_to_string(&path).unwrap();
            let map: BTreeMap<String, String> = serde_json::from_str(&raw)
                .unwrap_or_else(|e| panic!("invalid JSON in {code}.json: {e}"));
            assert!(
                map.get("_meta.name").is_some_and(|s| !s.trim().is_empty()),
                "{code}.json missing _meta.name"
            );
            for (key, value) in &map {
                if key.starts_with("_meta.") {
                    continue;
                }
                assert!(en.contains_key(key), "{code}.json has unknown key '{key}'");
                assert_eq!(
                    placeholders(value),
                    placeholders(&en[key]),
                    "placeholder mismatch in {code}.json for '{key}'"
                );
            }
            if code == "pt-BR" {
                let keys: BTreeSet<&String> =
                    map.keys().filter(|k| !k.starts_with("_meta.")).collect();
                assert_eq!(
                    keys, en_keys,
                    "pt-BR.json must translate every key in en.json"
                );
            }
        }
    }

    #[test]
    fn locale_resolution_priority_and_matching() {
        let pt = resolve_index("pt-BR").unwrap();
        assert_eq!(resolve_index("en"), Some(0));
        assert_eq!(resolve_index("en-US"), Some(0));
        assert_eq!(resolve_index("pt_br"), Some(pt));
        assert_eq!(resolve_index("pt"), Some(pt));
        assert_eq!(resolve_index("pt-PT"), Some(pt));
        assert_eq!(resolve_index("xx-YY"), None);
        assert_eq!(resolve_index("auto"), None);

        assert_eq!(
            resolve("en", Some("pt-BR"), Some("pt-BR"), Some("pt-BR")),
            0
        );
        assert_eq!(resolve("pt-BR", Some("en"), Some("en"), Some("en")), pt);
        assert_eq!(resolve("system", Some("en"), Some("en"), Some("pt-BR")), pt);
        assert_eq!(resolve("auto", Some("pt-BR"), Some("en"), Some("en")), pt);
        assert_eq!(resolve("auto", None, Some("pt-BR"), Some("en")), pt);
        assert_eq!(resolve("auto", None, None, Some("pt-BR")), pt);
        assert_eq!(resolve("auto", Some("xx"), Some("yy"), Some("zz")), 0);
    }
}
