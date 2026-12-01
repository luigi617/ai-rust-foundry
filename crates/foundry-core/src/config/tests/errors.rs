use super::keys;

// DES-0001 R-009, R-010: errors are ordered by position, positionless errors last.
#[test]
fn errors_are_ordered_by_position_with_positionless_errors_last() {
    let keys = keys("color = 1\n\"rules\" = { \"x.y\" = \"deny\" }\n");
    assert_eq!(keys, ["color", r#"rules."x.y""#, "schema-version"]);
}
