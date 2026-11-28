use fiducial_declare::patterns::{scan, Protected};

#[test]
fn jmbg_is_found_with_a_plausible_date() {
    assert!(scan("ID 0101990710006 issued").contains(&Protected::Jmbg));
    assert!(scan("JMBG:3112985730011").contains(&Protected::Jmbg));
}

#[test]
fn jmbg_needs_exactly_thirteen_digits_and_a_real_date() {
    assert!(!scan("0113990710006").contains(&Protected::Jmbg));
    assert!(!scan("010199071000").contains(&Protected::Jmbg));
    assert!(!scan("01019907100061").contains(&Protected::Jmbg));
    assert!(!scan("4001990710006").contains(&Protected::Jmbg));
}

#[test]
fn machine_readable_zone_is_found() {
    let line1 = format!("{:<<44}", "P<SRBPETROVIC<<MILAN");
    assert_eq!(line1.chars().count(), 44);
    assert!(scan(&line1).contains(&Protected::MachineReadableZone));
    assert!(!scan("THIS IS JUST A LONG SHOUTING LINE OF TEXT")
        .contains(&Protected::MachineReadableZone));
}

#[test]
fn date_of_birth_needs_a_keyword_near_a_date() {
    assert!(scan("Datum rođenja: 01.01.1990").contains(&Protected::DateOfBirth));
    assert!(scan("Date of birth 1990-01-31").contains(&Protected::DateOfBirth));
    assert!(scan("Датум рођења 12. 03. 1985").contains(&Protected::DateOfBirth));
    assert!(scan("born on 5/6/1971").contains(&Protected::DateOfBirth));
    assert!(!scan("Event date: 01.01.2027").contains(&Protected::DateOfBirth));
    assert!(!scan("Date of birth is not collected").contains(&Protected::DateOfBirth));
}

#[test]
fn street_address_is_found_in_latin_and_cyrillic() {
    assert!(scan("Ulica Kralja Petra 12").contains(&Protected::StreetAddress));
    assert!(scan("Bulevar oslobođenja 45a, Novi Sad").contains(&Protected::StreetAddress));
    assert!(scan("Кнез Михаилова улица 7").contains(&Protected::StreetAddress));
    assert!(scan("221B Baker Street").contains(&Protected::StreetAddress));
    assert!(scan("ul. Vojvode Stepe bb").contains(&Protected::StreetAddress));
    assert!(!scan("Main street food festival").contains(&Protected::StreetAddress));
}

#[test]
fn clean_text_has_no_hits() {
    assert!(scan("A public notice about opening hours: 9 to 17.").is_empty());
}
