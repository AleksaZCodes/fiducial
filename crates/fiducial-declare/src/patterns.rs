#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Protected {
    Jmbg,
    MachineReadableZone,
    DateOfBirth,
    StreetAddress,
}

impl Protected {
    pub fn code(self) -> &'static str {
        match self {
            Protected::Jmbg => "jmbg",
            Protected::MachineReadableZone => "mrz",
            Protected::DateOfBirth => "date-of-birth",
            Protected::StreetAddress => "street-address",
        }
    }
}

pub fn scan(text: &str) -> Vec<Protected> {
    let mut found = Vec::new();
    if has_jmbg(text) {
        found.push(Protected::Jmbg);
    }
    if has_mrz(text) {
        found.push(Protected::MachineReadableZone);
    }
    if has_date_of_birth(text) {
        found.push(Protected::DateOfBirth);
    }
    if has_street_address(text) {
        found.push(Protected::StreetAddress);
    }
    found
}

fn has_jmbg(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i - start == 13 && plausible_jmbg(&chars[start..i]) {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

fn plausible_jmbg(digits: &[char]) -> bool {
    let d: Vec<u32> = digits.iter().filter_map(|c| c.to_digit(10)).collect();
    if d.len() != 13 {
        return false;
    }
    let day = d[0] * 10 + d[1];
    let month = d[2] * 10 + d[3];
    (1..=31).contains(&day) && (1..=12).contains(&month)
}

fn has_mrz(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim();
        matches!(line.chars().count(), 30 | 36 | 44)
            && line
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '<')
            && line.chars().filter(|c| *c == '<').count() >= 3
    })
}

const BIRTH_KEYWORDS: &[&str] = &[
    "date of birth",
    "d.o.b",
    "dob",
    "born",
    "birth date",
    "birthdate",
    "datum rođenja",
    "datum rodjenja",
    "datum rodenja",
    "rođen",
    "rodjen",
    "rođena",
    "rodjena",
    "датум рођења",
    "рођен",
    "рођена",
];

fn has_date_of_birth(text: &str) -> bool {
    let lower = text.to_lowercase();
    for keyword in BIRTH_KEYWORDS {
        let mut from = 0;
        while let Some(pos) = lower[from..].find(keyword) {
            let end = from + pos + keyword.len();
            let window: String = lower[end..].chars().take(48).collect();
            if contains_date(&window) {
                return true;
            }
            from = end;
        }
    }
    false
}

fn contains_date(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let mut groups: Vec<usize> = Vec::new();
            let mut j = i;
            loop {
                let s = j;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                groups.push(j - s);
                if groups.len() == 3 {
                    break;
                }
                let mut k = j;
                if k < chars.len() && matches!(chars[k], '.' | '/' | '-') {
                    k += 1;
                    while k < chars.len() && chars[k] == ' ' {
                        k += 1;
                    }
                    if k < chars.len() && chars[k].is_ascii_digit() {
                        j = k;
                        continue;
                    }
                }
                break;
            }
            if groups.len() == 3 {
                let year_first = groups[0] == 4 && groups[1] <= 2 && groups[2] <= 2;
                let year_last = groups[2] == 4 && groups[0] <= 2 && groups[1] <= 2;
                if year_first || year_last {
                    return true;
                }
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    false
}

const STREET_WORDS: &[&str] = &[
    "ulica",
    "ulici",
    "ulice",
    "ul",
    "bulevar",
    "bul",
    "trg",
    "put",
    "street",
    "st",
    "avenue",
    "ave",
    "road",
    "rd",
    "улица",
    "улици",
    "ул",
    "булевар",
    "бул",
    "трг",
    "пут",
];

fn has_street_address(text: &str) -> bool {
    for line in text.lines() {
        let words: Vec<String> = line
            .split(|c: char| c.is_whitespace() || c == ',')
            .map(|w| {
                w.trim_matches(|c: char| c == '.' || c == ';')
                    .to_lowercase()
            })
            .filter(|w| !w.is_empty())
            .collect();
        for (idx, word) in words.iter().enumerate() {
            if !STREET_WORDS.contains(&word.as_str()) {
                continue;
            }
            let after = words.iter().skip(idx + 1).take(4);
            if after.into_iter().any(|w| is_house_number(w)) {
                return true;
            }
            let before_start = idx.saturating_sub(3);
            if words[before_start..idx].iter().any(|w| is_house_number(w)) && idx > 0 {
                return true;
            }
        }
    }
    false
}

fn is_house_number(word: &str) -> bool {
    word == "bb"
        || word == "бб"
        || (word.chars().next().is_some_and(|c| c.is_ascii_digit())
            && word.chars().count() <= 6
            && word
                .chars()
                .all(|c| c.is_ascii_digit() || c.is_alphabetic() || c == '/' || c == '-'))
}

pub fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
