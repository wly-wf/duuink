use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) enum TargetLanguage {
    #[serde(rename = "zh")]
    Chinese,
    #[serde(rename = "en")]
    English,
}

impl TargetLanguage {
    pub fn prompt_name(self) -> &'static str {
        match self { Self::Chinese => "Simplified Chinese", Self::English => "English" }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum TranslationDirection {
    #[default]
    Auto,
    Zh,
    En,
}

impl TranslationDirection {
    pub fn resolve(self, source: &str) -> TargetLanguage {
        match self {
            Self::Zh => TargetLanguage::Chinese,
            Self::En => TargetLanguage::English,
            Self::Auto => detect_target(source),
        }
    }
}

// Remove non-prose before counting language evidence. Never change the actual
// source sent to the translator. Matching backtick runs also handle code fences.
fn prose(source: &str) -> String {
    let mut output = String::new();
    let mut chars = source.chars().peekable();
    let mut ticks = 0;
    while let Some(c) = chars.next() {
        if c == '`' {
            let mut count = 1;
            while chars.peek() == Some(&'`') { chars.next(); count += 1; }
            if ticks == 0 { ticks = count; output.push(' '); }
            else if ticks == count { ticks = 0; output.push(' '); }
        } else if ticks == 0 {
            output.push(c);
        }
    }
    output.lines().map(|line| {
        line.split_whitespace().filter(|token| {
            !token.contains("://") && !token.starts_with("www.")
                && !token.contains('@') && !token.contains('_')
                && !token.starts_with('{') && !token.starts_with("${")
        }).collect::<Vec<_>>().join(" ")
    }).collect::<Vec<_>>().join("\n")
}

fn counts(text: &str) -> (usize, usize) {
    let chinese = text.chars().filter(|c| crate::is_cjk_character(*c)).count();
    let english = text.split(|c: char| !c.is_ascii_alphabetic()).filter(|word| {
        !word.is_empty()
            // Acronyms embedded in Chinese prose are weak language evidence.
            && !(chinese > 0 && word.len() <= 6 && word.chars().all(|c| c.is_ascii_uppercase()))
    }).count();
    (chinese, english)
}

pub(crate) fn detect_target(source: &str) -> TargetLanguage {
    let text = prose(source);
    let (chinese, english) = counts(&text);
    // Independent substantial Chinese and English sentences/paragraphs are
    // genuinely mixed. Resolve the ambiguity consistently to Chinese.
    let mut chinese_sentence = false;
    let mut english_sentence = false;
    for sentence in text.split(['\n', '.', '!', '?', '。', '！', '？', ';', '；']) {
        let (zh, en) = counts(sentence);
        chinese_sentence |= zh >= 6 && zh >= en * 3;
        english_sentence |= en >= 4 && en >= zh * 2;
    }
    if chinese_sentence && english_sentence { return TargetLanguage::Chinese; }
    // Count English words, not letters. Require clear Chinese predominance;
    // English, balanced mixtures, and absent evidence all default to Chinese.
    if chinese > 0 && (english == 0 || chinese >= english * 3) {
        TargetLanguage::English
    } else {
        TargetLanguage::Chinese
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_realistic_mixed_prose_and_non_prose() {
        for (source, expected) in [
            ("Please click 确定 to continue.", TargetLanguage::Chinese),
            ("这个 API 的 timeout 应该怎么设置？", TargetLanguage::English),
            ("React 怎么用？", TargetLanguage::English),
            ("Xilinx针对7系列FPGA", TargetLanguage::English),
            ("HELLO WORLD", TargetLanguage::Chinese),
            ("请先检查网络连接，然后重新启动应用程序。\nPlease check the network connection.", TargetLanguage::Chinese),
            ("请先检查网络连接。 Please check the network connection.", TargetLanguage::Chinese),
            ("请检查 `network connection timeout`。", TargetLanguage::English),
            ("Read `中文变量` before continuing.", TargetLanguage::Chinese),
            ("请访问 https://example.com/hello/world 获取帮助。", TargetLanguage::English),
            ("```rust\nlet 中文变量 = 123;\n```", TargetLanguage::Chinese),
            ("https://example.com/中文 123", TargetLanguage::Chinese),
            ("", TargetLanguage::Chinese),
        ] {
            assert_eq!(detect_target(source), expected, "{source}");
        }
    }

    #[test]
    fn fixed_direction_never_reverses_same_language_source() {
        for source in ["你好", "Hello", "中文 English", "123"] {
            assert_eq!(TranslationDirection::Zh.resolve(source), TargetLanguage::Chinese);
            assert_eq!(TranslationDirection::En.resolve(source), TargetLanguage::English);
        }
    }
}
