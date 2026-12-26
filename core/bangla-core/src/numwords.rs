//! Offline Bengali number-to-words converter using the South Asian Crore/Lakh system
//! (`কোটি`, `লক্ষ`, `হাজার`, `শত`). Ideal for invoices, cheques, reports, and official forms.

use crate::snippets::to_ascii_digits;

const BN_0_TO_99: &[&str] = &[
    "শূন্য",
    "এক",
    "দুই",
    "তিন",
    "চার",
    "পাঁচ",
    "ছয়",
    "সাত",
    "আট",
    "নয়",
    "দশ",
    "এগারো",
    "বারো",
    "তেরো",
    "চৌদ্দ",
    "পনেরো",
    "ষোলো",
    "সতেরো",
    "আঠারো",
    "উনিশ",
    "বিশ",
    "একুশ",
    "বাইশ",
    "তেইশ",
    "চব্বিশ",
    "পঁচিশ",
    "ছাব্বিশ",
    "সাতাশ",
    "আটাশ",
    "ঊনত্রিশ",
    "ত্রিশ",
    "একত্রিশ",
    "বত্রিশ",
    "তেত্রিশ",
    "চৌত্রিশ",
    "পঁয়ত্রিশ",
    "ছত্রিশ",
    "সাঁইত্রিশ",
    "আটত্রিশ",
    "ঊনচল্লিশ",
    "চল্লিশ",
    "একচল্লিশ",
    "বিয়াল্লিশ",
    "তেতাল্লিশ",
    "চুয়াল্লিশ",
    "পঁয়তাল্লিশ",
    "ছেচল্লিশ",
    "সাতচল্লিশ",
    "আটচল্লিশ",
    "ঊনপঞ্চাশ",
    "পঞ্চাশ",
    "একান্ন",
    "বাহান্ন",
    "তিপ্পান্ন",
    "চুয়ান্ন",
    "পঞ্চান্ন",
    "ছাপ্পান্ন",
    "সাতান্ন",
    "আটান্ন",
    "ঊনষাট",
    "ষাট",
    "একষট্টি",
    "বাষট্টি",
    "তেষট্টি",
    "চৌষট্টি",
    "পঁয়ষট্টি",
    "ছেষট্টি",
    "সাতষট্টি",
    "আটষট্টি",
    "ঊনসত্তর",
    "সত্তর",
    "একাত্তর",
    "বাহাত্তর",
    "তিয়াত্তর",
    "চুয়াত্তর",
    "পঁচাত্তর",
    "ছিয়াত্তর",
    "সাতাত্তর",
    "আটাত্তর",
    "ঊনআশি",
    "আশি",
    "একাশি",
    "বিরাশি",
    "তিরাশি",
    "চুরাশি",
    "পঁচাশি",
    "ছিয়াশি",
    "সাতাশি",
    "আটাশি",
    "ঊননব্বই",
    "নব্বই",
    "একানব্বই",
    "বিরানব্বই",
    "তিরানব্বই",
    "চুরানব্বই",
    "পঁচানব্বই",
    "ছিয়ানব্বই",
    "সাতানব্বই",
    "আটানব্বই",
    "নিরানব্বই",
];

/// Converts an integer (up to `999_99_99_99_999`) to natural Bengali words.
pub fn number_to_bengali_words(n: u64) -> String {
    if n == 0 {
        return BN_0_TO_99[0].to_owned();
    }
    let mut parts: Vec<String> = Vec::new();
    let mut rem = n;

    let crore = rem / 10_000_000;
    rem %= 10_000_000;
    if crore > 0 {
        if crore >= 100 {
            parts.push(number_to_bengali_words(crore));
        } else {
            parts.push(BN_0_TO_99[crore as usize].to_owned());
        }
        parts.push("কোটি".to_owned());
    }

    let lakh = rem / 100_000;
    rem %= 100_000;
    if lakh > 0 {
        parts.push(BN_0_TO_99[lakh as usize].to_owned());
        parts.push("লক্ষ".to_owned());
    }

    let thousand = rem / 1_000;
    rem %= 1_000;
    if thousand > 0 {
        parts.push(BN_0_TO_99[thousand as usize].to_owned());
        parts.push("হাজার".to_owned());
    }

    let hundred = rem / 100;
    rem %= 100;
    if hundred > 0 {
        parts.push(BN_0_TO_99[hundred as usize].to_owned());
        parts.push("শত".to_owned());
    }

    if rem > 0 {
        parts.push(BN_0_TO_99[rem as usize].to_owned());
    }

    parts.join(" ")
}

/// Parses either ASCII (`"1,250"`) or Bengali (`"১,২৫০"`) integers and formats Bengali words.
pub fn parse_and_spell_bengali_number(raw: &str) -> Option<String> {
    let normalized = to_ascii_digits(raw.trim()).replace([',', ' ', '_'], "");
    if normalized.is_empty() {
        return None;
    }
    if let Some((int_part, frac_part)) = normalized.split_once('.') {
        let int_val = int_part.parse::<u64>().ok()?;
        let mut out = number_to_bengali_words(int_val);
        if !frac_part.is_empty() && frac_part.bytes().all(|b| b.is_ascii_digit()) {
            out.push_str(" দশমিক");
            for b in frac_part.bytes() {
                out.push(' ');
                out.push_str(BN_0_TO_99[(b - b'0') as usize]);
            }
        }
        return Some(out);
    }
    let val = normalized.parse::<u64>().ok()?;
    Some(number_to_bengali_words(val))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_numbers_to_crore_lakh_bengali_words() {
        assert_eq!(number_to_bengali_words(0), "শূন্য");
        assert_eq!(number_to_bengali_words(1250), "এক হাজার দুই শত পঞ্চাশ");
        assert_eq!(
            parse_and_spell_bengali_number("১,২৫,০০০").as_deref(),
            Some("এক লক্ষ পঁচিশ হাজার")
        );
        assert_eq!(
            parse_and_spell_bengali_number("12.50").as_deref(),
            Some("বারো দশমিক পাঁচ শূন্য")
        );
    }
}
