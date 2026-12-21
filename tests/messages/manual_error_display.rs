/* Built-in imports */
use core::fmt;
/* Crate imports */
use nnn::{NNNewType as _, nnn};

#[nnn(
    manual_error_display,
    validators(
        not_empty,
        custom(with = |s: &String| s.parse::<u8>(), error = Parse(core::num::ParseIntError)),
    )
)]
struct Byte(String);

// The error type is the crate's own, so it can be implemented anywhere in it.
impl fmt::Display for ByteError {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::NotEmpty => fmt.write_str("give a byte"),
            Self::Parse(ref err) => write!(fmt, "not a byte: {err}"),
        }
    }
}

#[test]
fn user_display() {
    let error = Byte::try_new(String::new()).err().unwrap();
    assert_eq!(error.to_string(), "give a byte");
    let error = Byte::try_new("300".to_owned()).err().unwrap();
    assert_eq!(
        error.to_string(),
        "not a byte: number too large to fit in target type"
    );
    // Still an `Error`.
    let _: &dyn core::error::Error = &error;
}
