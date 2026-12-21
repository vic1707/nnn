/* Crate imports */
use nnn::{NNNewType as _, nnn};
/* Dependencies */
use rstest::rstest;
use serde::{Deserialize, Serialize};

#[nnn(
    derive(Debug, Serialize, Deserialize, PartialEq),
    nnn_derive(TryFrom),
    validators(positive)
)]
struct Foo(f64);

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct Data {
    pub foo: Foo,
}

#[rstest]
#[case(r#"{ "foo": 0.1 }"#, 0.1_f64)]
#[case(r#"{ "foo": 3.0 }"#, 3.0_f64)]
fn data_deserialization_valid(#[case] input: &str, #[case] expected: f64) {
    let deserialized =
        serde_json::from_str::<Data>(input).expect("Deserialization failed.");
    let expected_data = Data {
        foo: Foo::try_new(expected).expect("Should have a valid input."),
    };
    assert_eq!(deserialized, expected_data);
}

#[rstest]
#[case(r#"{ "foo": -3.0 }"#)]
#[case(r#"{ "foo": -0.0 }"#)]
#[case(r#"{ "foo": "0.0" }"#)]
#[case(r#"{ "foo": "coucou" }"#)]
fn data_deserialization_invalid(#[case] input: &str) {
    serde_json::from_str::<Data>(input).unwrap_err();
}

mod from_another_type {
    use nnn::nnn;
    use schemars::JsonSchema;
    use serde::Deserialize;

    fn words(text: String) -> Result<Vec<String>, String> {
        if text.contains(',') {
            return Err(format!(
                "{text:?} holds a comma: separate words with spaces"
            ));
        }
        Ok(text.split_whitespace().map(str::to_owned).collect())
    }

    #[nnn(
        derive(Debug, PartialEq, Deserialize<String>, JsonSchema),
        nnn_derive(TryFrom<String = words>),
        validators(not_empty => "give at least one word"),
    )]
    struct Words(Vec<String>);

    #[test]
    fn deserializes_from_the_source_then_validates() {
        let parsed = serde_json::from_str::<Words>(r#""a b""#).unwrap();
        assert_eq!(parsed, Words::try_from("a b".to_owned()).unwrap());
        let err = serde_json::from_str::<Words>(r#""""#).unwrap_err();
        assert!(
            err.to_string().starts_with("give at least one word"),
            "{err}"
        );
        let err = serde_json::from_str::<Words>(r#""a,b""#).unwrap_err();
        assert!(
            err.to_string().starts_with(r#""a,b" holds a comma"#),
            "{err}"
        );
        serde_json::from_str::<Words>(r#"["a"]"#).unwrap_err();
    }

    #[test]
    fn the_schema_is_the_source_s() {
        let schema =
            serde_json::to_value(schemars::schema_for!(Words)).unwrap();
        assert_eq!(schema["type"], "string");
    }
}
