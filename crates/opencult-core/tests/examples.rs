//! Every example in spec/examples must validate with no errors.

use opencult_core::check;

const EXAMPLES: &[(&str, &str)] = &[
    (
        "umami",
        include_str!("../../../spec/examples/umami/opencult.toml"),
    ),
    (
        "json-formatter",
        include_str!("../../../spec/examples/json-formatter/opencult.toml"),
    ),
];

#[test]
fn examples_are_valid() {
    for (name, src) in EXAMPLES {
        let (manifest, diagnostics) = check(src);
        let errors: Vec<String> = diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| d.to_string())
            .collect();
        assert!(
            manifest.is_some() && errors.is_empty(),
            "{name}: {errors:#?}"
        );
        assert_eq!(manifest.unwrap().listing.id, *name);
    }
}
