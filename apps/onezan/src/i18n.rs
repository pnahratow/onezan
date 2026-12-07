//! The UI's text in each language (Project Fluent): `i18n/<lang>.ftl`, built into the binary.
//!
//! Text is looked up by id with [`tr!`]: `tr!("options")`, `tr!("tries-of", n = 3, min = 6)`.
//! Ids are always literals, so a test can check that every id used is in every language and
//! that every message is used (see the tests below). Grammar that changes with a number
//! (plurals) or a word goes in the `.ftl` files, not in the code.
//!
//! The language is the profile's choice ([`crate::settings::Settings::language`]); missing,
//! the system's ([`system`]). Numbers with decimals go in as text, written the language's way
//! ([`dec`]): Fluent's own number options do not round.

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};
use unic_langid::{LanguageIdentifier, langid};

/// A language of the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    English,
    German,
}

impl Lang {
    pub const ALL: [Self; 2] = [Self::English, Self::German];

    /// Its id in the settings file: "en", "de".
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::German => "de",
        }
    }

    /// The language with id `id` (or a locale starting with it: "de-AT").
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        let lang = id.split(['-', '_', '.']).next().unwrap_or(id).to_ascii_lowercase();
        Self::ALL.into_iter().find(|l| l.id() == lang)
    }

    /// Its name in itself, for the language menu: "English", "Deutsch".
    #[must_use]
    pub const fn own_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::German => "Deutsch",
        }
    }

    const fn index(self) -> u8 {
        match self {
            Self::English => 0,
            Self::German => 1,
        }
    }

    const fn source(self) -> &'static str {
        match self {
            Self::English => include_str!("../i18n/en.ftl"),
            Self::German => include_str!("../i18n/de.ftl"),
        }
    }

    const fn langid(self) -> LanguageIdentifier {
        match self {
            Self::English => langid!("en"),
            Self::German => langid!("de"),
        }
    }
}

/// The system's language, when it is one the UI has; else English.
#[must_use]
pub fn system() -> Lang {
    sys_locale::get_locale()
        .and_then(|l| Lang::from_id(&l))
        .unwrap_or(Lang::English)
}

/// The choice, by index. Each test thread has its own, so tests can switch it.
#[cfg(not(test))]
static CURRENT: AtomicU8 = AtomicU8::new(0);
#[cfg(test)]
thread_local! {
    static CURRENT: AtomicU8 = const { AtomicU8::new(0) };
}

fn store_current(i: u8) {
    #[cfg(not(test))]
    CURRENT.store(i, Ordering::Relaxed);
    #[cfg(test)]
    CURRENT.with(|c| c.store(i, Ordering::Relaxed));
}

fn load_current() -> u8 {
    let i;
    #[cfg(not(test))]
    {
        i = CURRENT.load(Ordering::Relaxed);
    }
    #[cfg(test)]
    {
        i = CURRENT.with(|c| c.load(Ordering::Relaxed));
    }
    i
}

/// Shows the UI in `lang` from now on.
pub fn set(lang: Lang) {
    store_current(lang.index());
}

/// The language the UI is in.
#[must_use]
pub fn current() -> Lang {
    let i = load_current();
    Lang::ALL.into_iter().find(|l| l.index() == i).unwrap_or(Lang::English)
}

/// Every language's messages, in [`Lang::ALL`]'s order.
static BUNDLES: LazyLock<Vec<FluentBundle<FluentResource>>> =
    LazyLock::new(|| Lang::ALL.into_iter().map(bundle).collect());

/// The messages of `lang`. A file that does not parse in full keeps what does (the tests make
/// sure every file parses).
fn bundle(lang: Lang) -> FluentBundle<FluentResource> {
    let resource = FluentResource::try_new(lang.source().to_owned()).unwrap_or_else(|(partial, errors)| {
        log::error!("{}.ftl: {errors:?}", lang.id());
        partial
    });
    let mut bundle = FluentBundle::new_concurrent(vec![lang.langid()]);
    // No Unicode isolation marks round the values: egui would draw them as boxes.
    bundle.set_use_isolating(false);
    if let Err(errors) = bundle.add_resource(resource) {
        log::error!("{}.ftl: {errors:?}", lang.id());
    }
    bundle
}

/// Message `id` in the current language, with `args`; missing there, in English; missing in
/// English too, the id itself.
#[must_use]
pub fn text(id: &str, args: Option<&FluentArgs>) -> String {
    text_in(current(), id, args)
}

/// Message `id` in `lang` (see [`text`]).
#[must_use]
pub fn text_in(lang: Lang, id: &str, args: Option<&FluentArgs>) -> String {
    let find = |l: Lang| {
        BUNDLES
            .get(usize::from(l.index()))
            .and_then(|b| b.get_message(id).and_then(|m| m.value()).map(|p| (b, p)))
    };
    let Some((bundle, pattern)) = find(lang).or_else(|| find(Lang::English)) else {
        log::warn!("no text for {id}");
        return id.to_owned();
    };
    let mut errors = Vec::new();
    let out = bundle.format_pattern(pattern, args, &mut errors).into_owned();
    if !errors.is_empty() {
        log::warn!("{id}: {errors:?}");
    }
    out
}

/// `x` with `places` decimals, written the current language's way ("1.5", "1,5").
#[must_use]
pub fn dec(x: f64, places: usize) -> String {
    let s = format!("{x:.places$}");
    match current() {
        Lang::English => s,
        Lang::German => s.replace('.', ","),
    }
}

/// A message by id, with named arguments: `tr!("tries-of", n = 3, min = 6)`.
macro_rules! tr {
    ($id:literal) => {
        $crate::i18n::text($id, None)
    };
    ($id:literal, $($key:ident = $value:expr),+ $(,)?) => {{
        let mut args = fluent_bundle::FluentArgs::new();
        $(args.set(stringify!($key), $value);)+
        $crate::i18n::text($id, Some(&args))
    }};
}
pub(crate) use tr;

#[cfg(test)]
#[expect(
    clippy::arithmetic_side_effects,
    clippy::string_slice,
    reason = "tests reading the source as text, ASCII around the ids"
)]
mod tests {
    use super::*;
    use fluent_bundle::FluentValue;
    use fluent_syntax::ast;
    use std::collections::{BTreeMap, BTreeSet};

    /// Each message of `lang`'s file with the variables it uses.
    fn messages(lang: Lang) -> BTreeMap<String, BTreeSet<String>> {
        let resource = match FluentResource::try_new(lang.source().to_owned()) {
            Ok(r) => r,
            Err((_, errors)) => panic!("{}.ftl does not parse: {errors:?}", lang.id()),
        };
        let mut out = BTreeMap::new();
        for entry in resource.entries() {
            if let ast::Entry::Message(m) = entry {
                let mut vars = BTreeSet::new();
                if let Some(p) = &m.value {
                    variables(p, &mut vars);
                }
                assert!(
                    m.attributes.is_empty(),
                    "{}: no attributes, one message each",
                    m.id.name
                );
                out.insert(m.id.name.to_owned(), vars);
            }
        }
        out
    }

    fn variables(p: &ast::Pattern<&str>, out: &mut BTreeSet<String>) {
        for el in &p.elements {
            if let ast::PatternElement::Placeable { expression } = el {
                expression_variables(expression, out);
            }
        }
    }

    fn expression_variables(e: &ast::Expression<&str>, out: &mut BTreeSet<String>) {
        match e {
            ast::Expression::Select { selector, variants } => {
                inline_variables(selector, out);
                for v in variants {
                    variables(&v.value, out);
                }
            }
            ast::Expression::Inline(i) => inline_variables(i, out),
        }
    }

    fn inline_variables(i: &ast::InlineExpression<&str>, out: &mut BTreeSet<String>) {
        match i {
            ast::InlineExpression::VariableReference { id } => {
                out.insert(id.name.to_owned());
            }
            ast::InlineExpression::FunctionReference { arguments, .. } => {
                for a in &arguments.positional {
                    inline_variables(a, out);
                }
            }
            ast::InlineExpression::Placeable { expression } => expression_variables(expression, out),
            _ => {}
        }
    }

    /// The ids used in the source, `tr!("id"` and `text("id"`, with the variables passed.
    fn used() -> BTreeMap<String, BTreeSet<String>> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut files = Vec::new();
        let mut dirs = vec![std::path::PathBuf::from(dir)];
        while let Some(d) = dirs.pop() {
            for entry in std::fs::read_dir(d).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("i18n.rs") {
                    files.push(path);
                }
            }
        }
        for path in files {
            let src = std::fs::read_to_string(&path).unwrap();
            for (at, _) in src.match_indices("tr!(") {
                // A word of its own (not the end of `include_str!(`), the id next (maybe on
                // the next line).
                if src[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
                {
                    continue;
                }
                let after = src[at + 4..].trim_start();
                let Some(rest) = after.strip_prefix('"') else { continue };
                let id = &rest[..rest.find('"').unwrap()];
                // The arguments: up to the macro's closing parenthesis, by depth.
                let mut depth = 1;
                let mut end = 0;
                for (i, c) in rest.char_indices() {
                    match c {
                        '(' | '[' | '{' => depth += 1,
                        ')' | ']' | '}' => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        end = i;
                        break;
                    }
                }
                let args = &rest[id.len() + 1..end];
                let vars = args_names(args);
                let prev = out.insert(id.to_owned(), vars.clone());
                if let Some(prev) = prev {
                    assert_eq!(
                        prev,
                        vars,
                        "{id} is used with different arguments in {}",
                        path.display()
                    );
                }
            }
        }
        out
    }

    /// The names in `, a = x, b = f(y, z)`: identifiers followed by `=` at the top level.
    fn args_names(args: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut depth = 0i32;
        let mut part = String::new();
        let mut parts = Vec::new();
        for c in args.chars() {
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
            if c == ',' && depth == 0 {
                parts.push(std::mem::take(&mut part));
            } else {
                part.push(c);
            }
        }
        parts.push(part);
        for p in parts {
            if let Some((name, _)) = p.split_once('=') {
                let name = name.trim();
                if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    out.insert(name.to_owned());
                }
            }
        }
        out
    }

    #[test]
    fn every_language_has_every_message() {
        let en = messages(Lang::English);
        for lang in Lang::ALL {
            let other = messages(lang);
            let missing: Vec<_> = en.keys().filter(|k| !other.contains_key(*k)).collect();
            let extra: Vec<_> = other.keys().filter(|k| !en.contains_key(*k)).collect();
            assert!(missing.is_empty(), "{}.ftl lacks {missing:?}", lang.id());
            assert!(
                extra.is_empty(),
                "{}.ftl has {extra:?}, which en.ftl does not",
                lang.id()
            );
        }
    }

    /// Each language uses only variables the code passes, and each one passed is used by some
    /// language (German minor keys use the tonic in lower case, "fis-Moll"; English does not).
    #[test]
    fn every_message_used_is_there_with_the_variables_passed_and_every_one_there_is_used() {
        let all: Vec<_> = Lang::ALL.into_iter().map(|l| (l, messages(l))).collect();
        let used = used();
        for (id, passed) in &used {
            let mut somewhere = BTreeSet::new();
            for (lang, msgs) in &all {
                let have = msgs
                    .get(id)
                    .unwrap_or_else(|| panic!("{id} is used but not in {}.ftl", lang.id()));
                let unknown: Vec<_> = have.difference(passed).collect();
                assert!(
                    unknown.is_empty(),
                    "{}.ftl {id} uses {unknown:?}, not passed",
                    lang.id()
                );
                somewhere.extend(have.iter().cloned());
            }
            let unused: Vec<_> = passed.difference(&somewhere).collect();
            assert!(unused.is_empty(), "{id}: {unused:?} passed but used in no language");
        }
        let unused: Vec<_> = all[0]
            .1
            .keys()
            .filter(|k| !used.contains_key(*k) && !k.starts_with("test-"))
            .collect();
        assert!(unused.is_empty(), "in en.ftl but not used: {unused:?}");
    }

    #[test]
    fn every_message_formats_without_errors_in_every_language() {
        let used = used();
        for lang in Lang::ALL {
            let bundle = &BUNDLES[usize::from(lang.index())];
            for (id, vars) in &used {
                // Each variable as a number and as text, so selectors on both are tried.
                for value in [FluentValue::from(1), FluentValue::from(5), FluentValue::from("x")] {
                    let mut args = FluentArgs::new();
                    for v in vars {
                        args.set(v.clone(), value.clone());
                    }
                    let pattern = bundle.get_message(id).and_then(|m| m.value()).unwrap();
                    let mut errors = Vec::new();
                    let _ = bundle.format_pattern(pattern, Some(&args), &mut errors);
                    assert!(errors.is_empty(), "{}.ftl {id}: {errors:?}", lang.id());
                }
            }
        }
    }

    #[test]
    fn languages_come_from_ids_and_locales() {
        assert_eq!(Lang::from_id("de"), Some(Lang::German));
        assert_eq!(Lang::from_id("de-AT"), Some(Lang::German));
        assert_eq!(Lang::from_id("de_DE.UTF-8"), Some(Lang::German));
        assert_eq!(Lang::from_id("en-US"), Some(Lang::English));
        assert_eq!(Lang::from_id("fr"), None);
    }

    #[test]
    fn plurals_and_decimals_follow_the_language() {
        let n = |lang, n: u32| {
            let mut args = FluentArgs::new();
            args.set("n", n);
            text_in(lang, "test-plural", Some(&args))
        };
        assert_eq!(n(Lang::English, 1), "1 note");
        assert_eq!(n(Lang::English, 3), "3 notes");
        assert_eq!(n(Lang::German, 1), "1 Note");
        assert_eq!(n(Lang::German, 3), "3 Noten");
    }
}
