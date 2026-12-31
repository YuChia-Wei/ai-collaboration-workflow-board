use crate::{Record, hash, hex};

#[test]
fn arbitrary_readings_keep_their_spelling_after_decoding_and_canonical_sorting() {
    let raw = r#"{"z":[-0,1.00,1e2,4.50E+02,1.234567890123456789,18446744073709551617],"a":{"x":0.00000001}}"#;
    let parsed = Record::parse(raw.as_bytes()).unwrap();
    assert_eq!(parsed.to_string(), raw);
    assert_eq!(
        hash(&parsed),
        hex(
            r#"{"a":{"x":0.00000001},"z":[-0,1.00,1e2,4.50E+02,1.234567890123456789,18446744073709551617]}"#
        )
    );
    assert_eq!(parsed["z"][0].as_i64(), Some(0));
    assert_eq!(parsed["z"][0], 0_u64);
    assert_eq!(parsed["z"][0].as_u64(), Some(0));
    assert_eq!(Record::from(u64::MAX).as_u64(), Some(u64::MAX));
    assert_eq!(parsed["z"][1].as_i64(), None);
    assert_eq!(parsed["z"][2].as_i64(), None);
    assert_ne!(parsed["z"][0], Record::from(0));
    assert_eq!(parsed["z"][5].as_u64(), None);
    let view = parsed.into_display();
    assert_eq!(view["z"][5], "18446744073709551617");
}

#[test]
fn an_object_key_never_changes_a_reading_into_a_different_json_type() {
    let raw =
        r#"{"$serde_json::private::RawValue":"10","n":{"$serde_json::private::Number":"12"}}"#;
    let parsed = Record::parse(raw.as_bytes()).unwrap();
    assert!(parsed.is_object());
    assert!(parsed["n"].is_object());
    assert_eq!(parsed.to_string(), raw);
}

#[test]
fn invalid_json_duplicate_fields_and_excess_depth_are_refused_before_a_digest() {
    let too_deep = format!("{}0{}", "[".repeat(65), "]".repeat(65));
    for invalid in [
        r#"{"x":[{"a":1,"\u0061":2}]}"#,
        "[01]",
        "[1E-]",
        "[NaN]",
        "[1,]",
        r#"["\uD800"]"#,
        "[]null",
        &too_deep,
    ] {
        assert!(Record::parse(invalid.as_bytes()).is_err(), "{invalid}");
    }
    let maximum = format!("{}0{}", "[".repeat(64), "]".repeat(64));
    assert_eq!(
        Record::parse(maximum.as_bytes()).unwrap().to_string(),
        maximum
    );
}

#[test]
fn record_delimiters_match_standard_json_for_changed_or_truncated_input() {
    // The separate tests cover duplicate keys, extreme numbers and the depth
    // ceiling. Keep the corpus within the subset shared by both readers.
    let originals: &[&[u8]] = &[
        br#" { "entry" : [ {"name":"a\"b"},true,false,null,0.01 ] } "#,
        br#"[[],{},-1.23e+2,"\uD83C\uDF15", "ab\\c"]"#,
        "[\"清點 🏷\", \"\\t\",1, 0]".as_bytes(),
    ];
    let check = |bytes: &[u8]| {
        let standard = serde_json::from_slice::<serde_json::Value>(bytes);
        let exact = Record::parse(bytes);
        assert_eq!(
            standard.is_ok(),
            exact.is_ok(),
            "{:?}",
            String::from_utf8_lossy(bytes)
        );
        if let Ok(record) = exact {
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&record.to_string()).unwrap(),
                standard.unwrap()
            );
            assert_eq!(Record::read_saved(&record.to_string()).unwrap(), record);
        }
    };
    for original in originals {
        check(original);
        for i in 0..original.len() {
            check(&original[..i]);
            let mut changed = original.to_vec();
            for &byte in b" \r\n\t\x0b\xff\"\\,[]{},:-+e.0a" {
                changed[i] = byte;
                check(&changed);
            }
        }
    }
}
