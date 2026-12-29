use std::borrow::Cow;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use harper_core::DictWordMetadata;
use harper_core::spell::MutableDictionary;
use serde_json::Value;
use spellbook::Dictionary;

pub(super) struct SpellingDictionaries {
    words: Vec<String>,
    files: Vec<PathBuf>,
    loaded: OnceLock<LoadedDictionaries>,
}

#[derive(Default)]
pub(super) struct LoadedDictionaries {
    pub words: Option<Arc<MutableDictionary>>,
    hunspell: Vec<Dictionary>,
}

impl SpellingDictionaries {
    pub fn new(config: Option<&Value>) -> Self {
        Self {
            words: ["application_words", "project_words"]
                .into_iter()
                .flat_map(|key| super::string_list(config.and_then(|value| value.get(key))))
                .collect(),
            files: super::string_list(config.and_then(|value| value.get("custom_dictionaries")))
                .into_iter()
                .map(PathBuf::from)
                .collect(),
            loaded: OnceLock::new(),
        }
    }

    pub fn load(&self) -> &LoadedDictionaries {
        self.loaded.get_or_init(|| {
            let mut loaded = LoadedDictionaries::default();
            let mut words = MutableDictionary::new();
            let mut has_words = false;
            for word in &self.words {
                has_words |= add_word(&mut words, word);
            }
            for path in &self.files {
                match load_file(path, &mut words, &mut has_words) {
                    Ok(Some(dictionary)) => loaded.hunspell.push(dictionary),
                    Ok(None) => {}
                    Err(error) => crate::debug_log::warn_with_fields(
                        "自定义拼写词典加载失败",
                        [
                            ("path", path.to_string_lossy().as_ref()),
                            ("error", error.to_string().as_str()),
                        ],
                    ),
                }
            }
            loaded.words = has_words.then(|| Arc::new(words));
            loaded
        })
    }
}

impl LoadedDictionaries {
    pub fn accepts_hunspell(&self, word: &str) -> bool {
        self.hunspell
            .iter()
            .any(|dictionary| dictionary.check(word))
    }
}

fn add_word(dictionary: &mut MutableDictionary, word: &str) -> bool {
    let word = word.trim();
    if word.is_empty() || word.starts_with('#') || word.contains(char::is_whitespace) {
        return false;
    }
    dictionary.append_word_str(word, DictWordMetadata::default());
    true
}

fn load_file(
    path: &Path,
    words: &mut MutableDictionary,
    has_words: &mut bool,
) -> io::Result<Option<Dictionary>> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dic"))
    {
        match fs::read(path.with_extension("aff")) {
            Ok(aff) => {
                let dic = fs::read(path)?;
                let aff = aff.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&aff);
                let encoding = aff.split(|byte| *byte == b'\n').find_map(|line| {
                    let mut fields = std::str::from_utf8(line).ok()?.split_ascii_whitespace();
                    if fields.next()? == "SET" {
                        fields.next()
                    } else {
                        None
                    }
                });
                let encoding = match encoding {
                    Some(label) => {
                        encoding_rs::Encoding::for_label(label.as_bytes()).ok_or_else(|| {
                            io::Error::new(io::ErrorKind::InvalidData, "未知词典编码")
                        })?
                    }
                    None => encoding_rs::UTF_8,
                };
                let dic = dic.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&dic);
                return Dictionary::new(&decode(encoding, aff)?, &decode(encoding, dic)?)
                    .map(Some)
                    .map_err(|error| {
                        io::Error::new(io::ErrorKind::InvalidData, error.to_string())
                    });
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    let text = fs::read_to_string(path)?;
    for line in text.trim_start_matches('\u{feff}').lines() {
        *has_words |= add_word(words, line);
    }
    Ok(None)
}

fn decode<'a>(
    encoding: &'static encoding_rs::Encoding,
    bytes: &'a [u8],
) -> io::Result<Cow<'a, str>> {
    encoding
        .decode_without_bom_handling_and_without_replacement(bytes)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "词典内容不符合声明的编码"))
}
