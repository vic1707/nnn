#![allow(
    unknown_lints,
    reason = "`infallible_try_from` is newer than the MSRV."
)]
#![allow(
    clippy::infallible_try_from,
    reason = "Newtypes without validators have infallible conversions."
)]
/* Crate imports */
use nnn::nnn;

#[nnn(nnn_derive(TryFrom, TryFrom<f32>))]
struct Float(f64);

#[nnn(nnn_derive(TryFrom<_, i32>))]
struct Num(i64);

mod parsed {
    use nnn::{NNNewType as _, nnn};

    fn hex_byte(text: String) -> Result<u8, core::num::ParseIntError> {
        u8::from_str_radix(&text, 16)
    }

    mod bits {
        pub(super) fn parse_bits(text: &str) -> Result<u8, String> {
            u8::from_str_radix(text, 2)
                .map_err(|_| format!("{text:?} is not binary"))
        }
    }

    #[nnn(
        derive(Debug, PartialEq, Eq),
        nnn_derive(TryFrom<_, String = hex_byte, &str = bits::parse_bits, bool>),
        validators(min = 2 => "too small"),
    )]
    struct Byte(u8);

    #[test]
    fn parses_then_validates() {
        assert_eq!(
            Byte::try_from("ff".to_owned()).map(Byte::into_inner),
            Ok(255)
        );
        assert_eq!(Byte::try_from("11").map(Byte::into_inner), Ok(3));
        assert!(Byte::try_from(5_u8).is_ok());
        assert!(Byte::try_from(true).is_err());
        assert_eq!(
            Byte::try_from("01".to_owned()).unwrap_err().to_string(),
            "too small"
        );
    }

    #[test]
    fn parse_errors_go_to_the_function_s_variant() {
        let err = Byte::try_from("zz".to_owned()).unwrap_err();
        assert!(matches!(err, ByteError::HexByte(_)));
        assert_eq!(err.to_string(), "invalid digit found in string");
        let err = Byte::try_from("12").unwrap_err();
        assert_eq!(
            err,
            ByteError::ParseBits("\"12\" is not binary".to_owned())
        );
        assert_eq!(err.to_string(), "\"12\" is not binary");
    }

    #[nnn(derive(Debug), nnn_derive(TryFrom<String = hex_byte, &'static str = hex_str>))]
    struct Shared(u8);

    fn hex_str(text: &str) -> Result<u8, core::num::ParseIntError> {
        hex_byte(text.to_owned())
    }

    #[test]
    fn each_function_has_its_variant() {
        assert!(matches!(
            Shared::try_from("x").unwrap_err(),
            SharedError::HexStr(_)
        ));
    }
}
