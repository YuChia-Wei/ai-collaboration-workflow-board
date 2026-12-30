use board_wire::{OrdinalQuery, ordinal_equal};
#[test]
fn ordinal_search_uses_one_code_point_per_character_without_normalization() {
    for (term, value, included) in [
        ("診所", "診所", true),
        ("σ", "ς", true),
        ("Σ", "ς", true),
        ("é", "É", true),
        ("一Σ", "一ς", true),
        ("a", "Ａ", false),
        ("Œ", "œ", true),
        ("𐐀", "𐐨", true),
        ("K", "K", false),
        ("i", "İ", false),
        ("ı", "I", false),
        ("ſ", "S", false),
        ("ß", "ẞ", false),
        ("ß", "ss", false),
        ("Å", "Å", false),
        ("ff", "ﬀ", false),
        ("é", "e\u{301}", false),
    ] {
        assert_eq!(ordinal_equal(term, value), included, "{term} = {value}");
        assert_eq!(
            OrdinalQuery::new(term).matches(&format!("《{value}》")),
            included,
            "{term} in {value}"
        );
    }
}
