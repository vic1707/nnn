# nnn

[<img alt="github" src="https://img.shields.io/badge/github-vic1707/nnn-8da0cb?style=for-the-badge&labelColor=555555&logo=github" height="20">](https://github.com/vic1707/nnn)
[<img alt="crates.io" src="https://img.shields.io/crates/v/nnn.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/nnn)
[<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-nnn-66c2a5?style=for-the-badge&labelColor=555555&logo=docs.rs" height="20">](https://docs.rs/nnn)
[<img alt="lines" src="https://www.aschey.tech/tokei/github.com/vic1707/nnn?label=&style=for-the-badge&logo=https://simpleicons.org/icons/rust.svg?logoAsLabel%3D1?category%3Dcode" height="20">](https://github.com/vic1707/nnn)
[<img alt="maintenance" src="https://img.shields.io/badge/maintenance-activly--developed-brightgreen.svg?style=for-the-badge" height="20">](https://github.com/vic1707/nnn)

### nnn Crate Documentation

The `nnn` crate provides a procedural macro to help create [`newtype`](https://doc.rust-lang.org/rust-by-example/generics/new_types.html)s with validation and sanitization based on a specified set of rules. Its design focuses on being as slim and non-intrusive as possible.

#### Philosophy

The primary goal of `nnn` is to provide tools, not guardrails, the only errors returned by `nnn` are parsing/syntax errors and footguns.
(e.g., `nnn` allows using a `finite` validator on a `String`—though this will not compile because `String` lacks `.is_finite()`. The same applies to the `each` validator and sanitizer, which are only available on inner with `.iter()`.)

By design, `nnn` doesn’t “hold hands” or attempt to protect users from all possible mistakes. Instead, it prioritizes flexibility and assumes user expertise.

---

#### Inspirations

The `nnn` crate draws heavy inspiration from the excellent [`nutype`](https://docs.rs/nutype/), borrowing much of its syntax and approach. While `nutype` offers robust features, its internal complexity motivated this project.

This crate was developed as a fun, 3-week challenge to explore whether `nutype`'s functionality could be reimagined in a simpler form. The result is `nnn`, which aims to provide a more streamlined experience without sacrificing power.

---

#### Complete example

```rs
use nnn::nnn;

#[nnn(
    derive(Debug, PartialEq, Eq, PartialOrd, Ord),
    nnn_derive(TryFrom),
    consts(
            ZERO = 0.0_f64,
        pub ONE = 1.0_f64,
    ),
    default = 5.0_f64,
    validators(finite, positive),
    sanitizers(custom = |v: f64| v.abs()),
    // Serialize & Deserialize are only available in test env.
    cfg(test, derive(Serialize, Deserialize)),
    attrs(
        repr(transparent),
    ),
)]
struct PositiveFiniteFloat(f64);
```

I encourage you to see what code is generated using [`cargo-expand`](https://github.com/dtolnay/cargo-expand).

#### Usage

Every argument in a `nnn` declaration must be provided in a single macro invocation, so

```rs
#[nnn(derive(Debug))]
#[nnn(default = 5.0_f64)]
struct Dummy(f64);
```

is invalid.

Note that `derive` and other attributes must be passed via `nnn` to make it clear that `nnn` manages them. Doc comments (`///`) are the exception: write them on the type as usual.

##### Arguments

Below is a complete list of supported arguments for the `nnn` macro:

- **`cfg(<condition>, <nnn_arguments>)`**: Adds conditional compilation to the provided arguments.

- **`consts(pub EIGHT = 8, pub(in crate) NINE = 9, ...)`**: Defines associated constants for the newtype.
  _Note:_ `nnn` will generate unit tests ensuring these values are correct.

- **`derive(<traits>, ...)`**: Specifies standard Rust derives for the newtype.

- **`nnn_derive(<traits>, ...)`**: Declares specific derives re-implemented by `nnn` that ensure validation and sanitization are applied where appropriate.

- **`default` or `default = ...`**: Defines a default value for the newtype. Can be either:

  - `#[nnn(default)]`: Uses the inner type's default value.
  - `#[nnn(default = ...)]`: Specifies a custom default value.

  _Note:_ `nnn` will generate a unit test ensuring the default value is correct.

- **`new_unchecked`**: Enables the generation of the unsafe method `const fn new_unchecked(v: <inner>) -> Self` that bypasses validation and sanitization.

- **`sanitizers(<list of sanitizers>)`**: Declares a list of sanitizers to apply to the input.
  _Note:_ Sanitization is executed **before** validation.

- **`validators(<list of validators>)`**: Declares a list of validators to ensure the input meets the desired conditions.

- **`attrs(<attributes to pass down to the newtype>)`**: Specifies additional attributes for the newtype, such as `#[repr(C)]` or `#[non_exhaustive]`.

- **`error_attrs(<attributes to pass down to the error type>)`**: Specifies additional attributes for the generated error type. Useful for adding derives conditionally, e.g. `error_attrs(cfg_attr(feature = "defmt", derive(defmt::Format)))`.

  ```rs
  #[nnn(error_attrs(cfg_attr(feature = "defmt", derive(defmt::Format))), validators(not_empty))]
  struct MyName(String);
  // Error enum gets: #[cfg_attr(feature = "defmt", derive(defmt::Format))]
  //                  #[derive(Debug, Clone, PartialEq, Eq)]
  //                  pub enum MyNameError { NotEmpty }
  ```

- **`manual_error_display`**: Doesn't generate `Display` for the error type, so you write your own. The error type belongs to your crate, so you can implement it next to the newtype. It can't be used inside `cfg(...)`, nor together with [messages](#messages).

  ```rs
  #[nnn(manual_error_display, validators(not_empty))]
  struct Name(String);

  impl core::fmt::Display for NameError {
      fn fmt(&self, fmt: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
          match *self {
              Self::NotEmpty => fmt.write_str("a name cannot be empty"),
          }
      }
  }
  ```

##### Derive Handling

While most derives are passed through transparently, there are exceptions:

1. **`Eq` & `Ord`**

Automatically implemented except when the `finite` or `not_nan` validator is provided, in which case a manual implementation is generated.

2. **`Deserialize`**

Passed transparently, with `nnn` injecting `#[serde(try_from = "<inner>")]` to ensure validation and sanitization during deserialization.

`Deserialize<Source>` deserializes a `Source` instead, with `#[serde(try_from = "Source")]`. The newtype must implement `TryFrom<Source>`, such as with `nnn_derive(TryFrom<Source = function>)`. When `JsonSchema` is derived too, `nnn` also injects `#[schemars(with = "Source")]`, so the schema describes what is deserialized:

```rs
#[nnn(
    derive(Deserialize<String>, JsonSchema),
    nnn_derive(TryFrom<String = hex_byte>),
)]
struct Byte(u8);
```

**Note:** Some derives are disallowed as they bypass validation. For these cases, `nnn` provides a custom `nnn_derive` to replace standard derives while ensuring validation and sanitization are preserved.

##### Custom derives

`nnn` provides custom implementations of some common derives to implement `nnn`'s guarantees.

1. **`Into`/`From`/`Borrow`/`AsRef`/`Deref`**

These derives their respective traits to convert from a new-type to its inner type.
These derives can take generic inputs as parameters, `#[nnn(nnn_derive(Into<i8, i16, i32>))]` will generate derives for `Into<i8>`/`Into<i16>`/`Into<i32>` for the new_type. `#[nnn(nnn_derive(Into))]` still defaults to deriving `Into<inner_type>`.

_Note:_ `_`as a generic parameter will be translated to`<inner_type>`, e.g:

```rs
#[nnn(nnn_derive(From<_>))]
struct A(i8);
```

will implement `From<i8>` for the new-type.

2. **`TryFrom`**

Implements `TryFrom` and calls the `try_new` methods.
`TryFrom` can take generic parameters as parameters, `#[nnn(nnn_derive(TryFrom<i8, i16, i32>))]` will generate derives for `TryFrom<i8>`/`TryFrom<i16>`/`TryFrom<i32>`. `#[nnn(nnn_derive(TryFrom))]` still defaults to deriving `TryFrom<inner_type>`.

_Note:_ `_` as a generic parameter will be translated to `<inner_type>`, e.g:

```rs
#[nnn(nnn_derive(TryFrom<_>))]
struct A(i8);
```

will implement `TryFrom<i8>` for the new-type.

A target can name a function that parses it into the inner type, `Type = function`. The parsed value is then sanitized and validated:

```rs
fn hex_byte(text: String) -> Result<u8, core::num::ParseIntError> {
    u8::from_str_radix(&text, 16)
}

#[nnn(nnn_derive(TryFrom<String = hex_byte, &str = parse::from_bits>))]
struct Byte(u8);
```

The function must return `Result<Inner, E>` with `E: Display`. Its error is kept as text in an error variant named after the function in `PascalCase`: `ByteError::HexByte(String)`, which displays the text as is. Two targets naming the same function share its variant. Only a path is accepted, not a closure: its body would read the closing `>` as "greater than".

3. **`FromStr`**

Generates an implementation using the inner `FromStr` implementation and passing parsed value through sanitization and validation.
It generates the following error enum implementing `Debug`, `Clone`, `PartialEq`, `Eq`, `Display` and `Error`.

```rs
enum /* new_type's name */ParseError {
    InnerParse(</* inner_type */ as ::core::str::FromStr>::Err),
    Validation(/* new_type's name */Error),
}
```

4. `IntoIterator`

Implements `IntoIterator` for the new-type and a reference to it, the iterator yields items from the inner type's iterator implementation.

---

#### Sanitizers

_To see examples, each sanitizer is tested in the [test folder](./tests/sanitizers)._

The `sanitizers` argument accepts the following options:

- **Iterables**:

  - `each(...)`: Applies sanitizers to each element in a collection.
  - `sort`: Sorts the elements in the collection.
  - `dedup`: Removes duplicate elements from the collection using rust's `dedup` which only removes consecutive duplicates.

- **Strings**:

  - `trim`: Removes leading and trailing whitespace.
  - `lowercase`: Converts the string to lowercase.
  - `uppercase`: Converts the string to uppercase.

- **Common**:
  - `custom = ...`: Specifies a custom sanitization function.

---

#### Validators

_To see examples, each validator is tested in the [test folder](./tests/validators)._

Each validator generates a specific variant for the corresponding error type which has the same visibility as the `new_type`.
This error enum implements the traits: `Debug`, `Error`, `Display`, `Clone`, `PartialEq`, `Eq`.

```rs
enum /* new_type's name */Error {
    Positive,
    Finite,
    /// idx of the problematic element, inner error
    Each(usize, Box<Self>),
    /* ... */
}
```

The `validators` argument accepts the following options:

- **Iterables**:

  - `not_empty`: Ensures an iterable is not empty.
  - `each(...)`: Applies validators to each element in an iterable.
  - `min_length = ...`: Ensures the iterable has a minimum length.
  - `min_length_or_eq = ...`: Ensures the iterable has a minimum length or is equal to the specified length.
  - `length = ...`: Ensures the iterable has an exact length.
  - `max_length = ...`: Ensures the iterable has a maximum length.
  - `max_length_or_eq = ...`: Ensures the iterable has a maximum length or is equal to the specified length.

- **Numerics**:

  - `min = ...`: Ensures the value is greater than this value.
  - `min_or_eq = ...`: Ensures the value is greater than or equal to this value.
  - `max = ...`: Ensures the value is less than this value.
  - `max_or_eq = ...`: Ensures the value is less than or equal to this value.
  - `positive`: Ensures the value is positive (excluding 0/-0/NAN).
  - `negative`: Ensures the value is negative (excluding 0/-0/NAN).

- **Float specifics**:

  - `finite`: Ensures the value is finite.
  - `not_infinite`: Ensures the value is not infinite.
  - `not_nan`: Ensures the value is not NaN.

- **String specifics**:

  - `regex = ...`: Ensures the string matches a regular expression. You can pass a raw string or a variable.
    _Note:_ A test is generated to ensure the pattern is valid.
    _Note2:_ raw string regex can be checked at compile time with an optional feature (see: [Optional Features](#Optional-Features)).

- **Common**:

  - `exactly = ...`: Ensures the value is equal to the specified value.
  - `one_of = [...]`: Ensures the value is equal to one of the listed values. Accepts an array or anything with `.iter()`.
  - `custom(with = ..., error = ...)`: Validates using a custom function, specifying an error variant. The expected return type depends on the error variant: if it has fields, the expression must return `Result<_, E>` and the error displays `E`; if it is a unit variant, the expression must return `bool`.
  - `predicate(with = ..., error_name = ...)`: Uses a predicate function with an optional custom error variant name (defaults to `Predicate`).

##### _Note:_ The `with =` argument to the `custom` and `predicate` validator/sanitizer can be of 3 forms:

- **inlined closure:** `with = |str: &String| f64::from_str(str)`
- **function path:** `with = f64::from_str`
- **inlined block:**
  These must use the variable `mut value: <inner>`.
  - _For validators (Result-returning):_ `with = { f64::from_str(&value) }`
  - _For validators (bool-returning):_ `with = { value[0] & 0x0F == 0x02 }`
  - _For sanitizers:_ `with = { value = value.to_uppercase(); }`

##### Messages

Write `=> "message"` after any validator to replace its default message. The message is displayed as is, without the `[TypeName]` prefix.

```rs
#[nnn(validators(
    not_empty => "a name cannot be empty",
    max_length_or_eq = 64 => "a name has at most 64 characters",
    predicate(with = |name: &String| name.is_ascii(), error_name = NotAscii) => "a name is ASCII",
    each(not_empty => "no empty item"),
))]
```

A `custom` validator whose error holds a field can show it with `{0}`:

```rs
#[nnn(validators(
    custom(with = |s: &String| s.parse::<u8>(), error = NotAByte(core::num::ParseIntError)) => "not a byte: {0}",
))]
```

A message belongs to the error variant. Validators returning the same variant (two `not_empty`, or two `custom` with the same `error`) share it, so giving them different messages is an error.

---

#### Optional Features

- **Compile-Time Regex**: When `regex_validation` is enabled, raw literal regex patterns are validated at compile time, so you don't have to run the generated test every time.

---

#### Why that name

For those who wonder, the name `nnn` reflects a 3-week, carefree adventure with no expectations — it's simply 'n' for 'newtype', tapped a random number of times.

![](https://i.makeagif.com/media/9-14-2024/8wcpfp.gif)

Ladies and Gentelmens, welcome to n-n-n-newtypes.

#### License

This project is licensed under the **[WTFPL](./LICENSE)**.
