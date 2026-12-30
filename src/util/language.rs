use libretro::Language;
use ruffle_core::backend::ui::LanguageIdentifier;

/// The tag that Ruffle knows `language` by, with the region that its translations need.
pub fn to_language_identifier(language: Language) -> LanguageIdentifier {
    let tag = match language {
        // libretro.h says to fall back to English.
        Language::English | Language::Unknown(_) => "en-US",
        Language::Japanese => "ja-JP",
        Language::French => "fr-FR",
        Language::Spanish => "es-ES",
        Language::German => "de-DE",
        Language::Italian => "it-IT",
        Language::Dutch => "nl-NL",
        Language::PortugueseBrazil => "pt-BR",
        Language::PortuguesePortugal => "pt-PT",
        Language::Russian => "ru-RU",
        Language::Korean => "ko-KR",
        Language::ChineseTraditional => "zh-TW",
        Language::ChineseSimplified => "zh-CN",
        Language::Esperanto => "eo-UY", // What Ruffle's translation is called.
        Language::Polish => "pl-PL",
        Language::Vietnamese => "vi-VN",
        Language::Arabic => "ar-SA",
        Language::Greek => "el-GR",
        Language::Turkish => "tr-TR",
        Language::Slovak => "sk-SK",
        Language::Persian => "fa-IR",
        Language::Hebrew => "he-IL",
        Language::Asturian => "ast-ES",
        Language::Finnish => "fi-FI",
        Language::Indonesian => "id-ID",
        Language::Swedish => "sv-SE",
        Language::Ukrainian => "uk-UA",
        Language::Czech => "cs-CZ",
        Language::CatalanValencia => "ca-ES-valencia",
        Language::Catalan => "ca-ES",
        Language::BritishEnglish => "en-GB",
        Language::Hungarian => "hu-HU",
        Language::Belarusian => "be-BY",
        Language::Galician => "gl-ES",
        // Ruffle's translation is `nb-NO`, but it tells movies that `nb` is English.
        Language::Norwegian => "no",
        Language::Irish => "ga-IE",
        Language::Thai => "th-TH",
    };

    tag.parse().expect("Every tag should be valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_language_identifier_takes_every_language() {
        let is_known = |language: &Language| !matches!(language, Language::Unknown(_));
        let known = (0..).map(Language::from_raw).take_while(is_known);

        for language in known.chain([Language::Unknown(-1)]) {
            to_language_identifier(language);
        }
    }
}
