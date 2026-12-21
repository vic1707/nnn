/* Crate imports */
use nnn::{NNNewType as _, nnn};

fn error<T: nnn::NNNewType>(value: T::Inner) -> String
where
    T::Error: ToString,
{
    T::try_new(value).err().map(|err| err.to_string()).unwrap()
}

#[nnn(validators(
    not_empty => "a name cannot be empty",
    max_length_or_eq = 3 => "a name has at most 3 letters",
    predicate(with = |s: &String| s.is_ascii(), error_name = NotAscii) => "a name is ASCII",
))]
struct Name(String);

#[test]
fn bare_validator() {
    assert_eq!(error::<Name>(String::new()), "a name cannot be empty");
}

#[test]
fn validator_with_value() {
    assert_eq!(
        error::<Name>("abcd".to_owned()),
        "a name has at most 3 letters"
    );
}

#[test]
fn validator_with_parentheses() {
    assert_eq!(error::<Name>("é".to_owned()), "a name is ASCII");
}

#[nnn(validators(
    min = 3 => "too small",
    one_of = [4, 5] => "neither 4 nor 5",
))]
struct Small(i32);

#[test]
fn expression_ends_before_the_arrow() {
    assert_eq!(error::<Small>(1), "too small");
    assert_eq!(error::<Small>(6), "neither 4 nor 5");
}

#[nnn(validators(
    custom(with = |s: &String| s.parse::<u8>(), error = Parse(core::num::ParseIntError)) => "not a byte",
))]
struct Messaged(String);

#[nnn(validators(
    custom(with = |s: &String| s.parse::<u8>(), error = Parse(core::num::ParseIntError)),
))]
struct Forwarded(String);

#[test]
fn custom_error_with_a_field() {
    assert_eq!(error::<Messaged>("x".to_owned()), "not a byte");
    assert_eq!(
        error::<Forwarded>("x".to_owned()),
        "[Forwarded] invalid digit found in string"
    );
}

#[nnn(validators(
    custom(with = |s: &String| s.parse::<u8>(), error = Parse(core::num::ParseIntError)) => "{0}, in {0}",
))]
struct Field(String);

#[nnn(validators(
    custom(with = |s: &String| s.parse::<u8>(), error = Parse(core::num::ParseIntError)) => "{0}",
))]
struct OnlyField(String);

#[test]
fn messages_show_the_field() {
    assert_eq!(
        error::<Field>("x".to_owned()),
        "invalid digit found in string, in invalid digit found in string"
    );
    assert_eq!(
        error::<OnlyField>("x".to_owned()),
        "invalid digit found in string"
    );
}

#[nnn(validators(each(not_empty => "no empty item")))]
struct Inner(Vec<String>);

#[nnn(validators(each(not_empty) => "no empty item, anywhere"))]
struct Outer(Vec<String>);

#[test]
fn each_and_its_steps() {
    assert_eq!(
        error::<Inner>(vec!["a".to_owned(), String::new()]),
        "[Inner] Error: 'no empty item', at index 1."
    );
    assert_eq!(
        error::<Outer>(vec![String::new()]),
        "no empty item, anywhere"
    );
}

/// The list's own `not_empty` shares `NotEmpty` with the items' one, so the
/// message written on either applies to both.
#[nnn(validators(not_empty, each(not_empty => "empty")))]
struct Shared(Vec<String>);

#[test]
fn shared_variant_takes_the_message() {
    assert_eq!(error::<Shared>(vec![]), "empty");
}

#[nnn(validators(
    regex = r"^[a-z]+$" => "lower-case letters only",
))]
struct Lower(String);

#[test]
fn regex() {
    assert_eq!(error::<Lower>("A".to_owned()), "lower-case letters only");
}

#[nnn(
    cfg(test, validators(not_empty => "empty, under test")),
    validators(max_length = 2),
)]
struct Conditional(String);

#[test]
fn conditional_message() {
    assert_eq!(error::<Conditional>(String::new()), "empty, under test");
    assert_eq!(
        error::<Conditional>("abc".to_owned()),
        "[Conditional] Length should be lesser than 2."
    );
}
