/* Built-in imports */
extern crate alloc;
use alloc::{boxed::Box, format, string::ToString as _, vec, vec::Vec};
/* Crate imports */
use crate::{
    codegen,
    utils::{
        closure::CustomFunction, regex_input::RegexInput,
        syn_ext::SynParseBufferExt as _,
    },
};
/* Dependencies */
use quote::{ToTokens as _, format_ident};
use syn::{
    parse::{Parse, ParseStream},
    parse_quote,
    punctuated::Punctuated,
    token::Comma,
};

#[allow(clippy::large_enum_variant)]
pub(crate) enum Validator {
    // Containers
    NotEmpty,
    Each(Punctuated<Self, Comma>),
    MinLength(syn::Expr),
    MinLengthOrEq(syn::Expr),
    Length(syn::Expr),
    MaxLength(syn::Expr),
    MaxLengthOrEq(syn::Expr),
    // Numerics
    Min(syn::Expr),
    MinOrEq(syn::Expr),
    Max(syn::Expr),
    MaxOrEq(syn::Expr),
    Positive,
    Negative,
    // Float specifics
    Finite,
    NotInfinite,
    NotNAN,
    // String specifics
    Regex(RegexInput),
    // Commons
    Exactly(syn::Expr),
    OneOf(syn::Expr),
    Custom {
        check: CustomFunction,
        error: syn::Variant,
    },
    Predicate {
        check: CustomFunction,
        // if optional and defaults to `Predicate`.
        variant: syn::Ident,
    },
    /// `<validator> => "message"`: its error displays the message as is.
    Messaged {
        validator: Box<Self>,
        message: syn::LitStr,
    },
}

impl codegen::Gen for Validator {
    fn gen_impl(
        &self,
        ctx: &crate::Context,
    ) -> impl Iterator<Item = codegen::Implementation> {
        [
            codegen::Implementation::ErrorVariant(self.variant()),
            codegen::Implementation::ErrorMessageArm(self.message_arms()),
            codegen::Implementation::ErrorDisplayArm(self.display_arm(ctx)),
            codegen::Implementation::ValidityCheck(self.check(ctx)),
        ]
        .into_iter()
    }

    fn gen_tests(
        &self,
        _: &crate::Context,
    ) -> impl Iterator<Item = codegen::TestFn> {
        let mut validator = self;
        while let Self::Messaged {
            validator: ref inner,
            ..
        } = *validator
        {
            validator = inner;
        }
        if let Self::Regex(ref regex) = *validator {
            let check: syn::Stmt = match *regex {
                RegexInput::Path(ref path) => {
                    parse_quote! { ::regex::Regex::new(#path.as_str()).unwrap(); }
                },
                RegexInput::StringLiteral(ref lit) => {
                    parse_quote! { ::regex::Regex::new(&#lit).unwrap(); }
                },
            };

            vec![parse_quote! {
                #[test]
                fn regex_validator_should_be_valid() {
                    #check
                }
            }]
        } else {
            vec![]
        }.into_iter()
    }
}

#[expect(clippy::too_many_lines, reason = "Lots of validators.")]
impl Validator {
    pub(crate) fn excludes_float_nan(&self) -> bool {
        #[expect(clippy::wildcard_enum_match_arm, reason = "_")]
        // Note: Self::Cfg will always be false. See the readme.
        match *self {
            Self::Each(ref steps) => steps.iter().any(Self::excludes_float_nan),
            Self::Finite | Self::NotNAN => true,
            Self::Messaged { ref validator, .. } => {
                validator.excludes_float_nan()
            },
            _ => false,
        }
    }

    pub(crate) fn variant(&self) -> Punctuated<syn::Variant, Comma> {
        match *self {
            // Containers
            Self::NotEmpty => parse_quote! { NotEmpty },
            Self::Each(ref steps) => {
                let steps_variants = steps.iter().map(Self::variant);
                parse_quote! {
                    Each(usize, Box<Self>),
                    #(#steps_variants),*
                }
            },
            Self::MinLength(_) => parse_quote! { MinLength },
            Self::MinLengthOrEq(_) => parse_quote! { MinLengthOrEq },
            Self::Length(_) => parse_quote! { Length },
            Self::MaxLength(_) => parse_quote! { MaxLength },
            Self::MaxLengthOrEq(_) => parse_quote! { MaxLengthOrEq },
            // Numerics
            Self::Min(_) => parse_quote! { Min },
            Self::MinOrEq(_) => parse_quote! { MinOrEq },
            Self::Max(_) => parse_quote! { Max },
            Self::MaxOrEq(_) => parse_quote! { MaxOrEq },
            Self::Positive => parse_quote! { Positive },
            Self::Negative => parse_quote! { Negative },
            // Float specifics
            Self::Finite => parse_quote! { Finite },
            Self::NotInfinite => parse_quote! { NotInfinite },
            Self::NotNAN => parse_quote! { NotNAN },
            // String specifics
            Self::Regex(_) => parse_quote! { Regex },
            // Commons
            Self::Exactly(_) => parse_quote! { Exactly },
            Self::OneOf(_) => parse_quote! { OneOf },
            Self::Custom { ref error, .. } => {
                parse_quote! { #error }
            },
            Self::Predicate { ref variant, .. } => {
                parse_quote! { #variant }
            },
            Self::Messaged { ref validator, .. } => validator.variant(),
        }
    }

    /// The error variant this validator itself returns: the first of
    /// [`Self::variant`], which also lists those of nested validators.
    fn own_variant(&self) -> syn::Ident {
        self.variant()
            .first()
            .map_or_else(|| format_ident!("Unknown"), |v| v.ident.clone())
    }

    /// The `(variant, message)` pairs written with `=>`, nested ones included.
    pub(crate) fn messages(&self) -> Vec<(syn::Ident, syn::LitStr)> {
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "Only two hold messages."
        )]
        match *self {
            Self::Each(ref steps) => {
                steps.iter().flat_map(Self::messages).collect()
            },
            Self::Messaged {
                ref validator,
                ref message,
            } => {
                let mut messages =
                    vec![(validator.own_variant(), message.clone())];
                messages.extend(validator.messages());
                messages
            },
            _ => vec![],
        }
    }

    /// Display arms for the messages written with `=>`. They come before the
    /// default arms, so a message applies to its variant whichever validator
    /// returns it.
    fn message_arms(&self) -> Vec<syn::Arm> {
        self.messages()
            .into_iter()
            .map(|(variant, message)| {
                let text = message.value();
                if !text.contains(FIELD) {
                    return parse_quote! { Self::#variant { .. } => fmt.write_str(#message), };
                }
                let mut parts = text.split(FIELD);
                let first = parts.next().unwrap_or_default();
                let rest = parts.collect::<Vec<_>>();
                parse_quote! {
                    Self::#variant(ref field, ..) => {
                        fmt.write_str(#first)?;
                        #(
                            ::core::fmt::Display::fmt(field, fmt)?;
                            fmt.write_str(#rest)?;
                        )*
                        Ok(())
                    },
                }
            })
            .collect()
    }

    pub(crate) fn check(&self, _ctx: &crate::Context) -> syn::Block {
        match *self {
            // Containers
            Self::NotEmpty => {
                parse_quote! {{ if value.is_empty() { return Err(<Self as nnn::NNNewType>::Error::NotEmpty) } }}
            },
            Self::Each(ref checks) => {
                let inner_branches = checks.iter().map(|val| val.check(_ctx));
                parse_quote! {{
                    // TODO: is .cloned() really the solution ?
                    value.iter().cloned().enumerate().try_for_each(
                        |(idx, value)| {
                            // Used to avoid short circuits from `return` statements in branches
                            let check = || {
                                #(#inner_branches;)*
                                Ok(())
                            };
                            check().map_err(|err| <Self as nnn::NNNewType>::Error::Each(idx, Box::new(err)))
                        }
                    )?
                }}
            },
            Self::MinLength(ref val) => {
                parse_quote! {{ if !(value.len() > #val) { return Err(<Self as nnn::NNNewType>::Error::MinLength) } }}
            },
            Self::MinLengthOrEq(ref val) => {
                parse_quote! {{ if !(value.len() >= #val) { return Err(<Self as nnn::NNNewType>::Error::MinLengthOrEq) } }}
            },
            Self::Length(ref val) => {
                parse_quote! {{ if value.len() != #val { return Err(<Self as nnn::NNNewType>::Error::Length) } }}
            },
            Self::MaxLength(ref val) => {
                parse_quote! {{ if !(value.len() < #val) { return Err(<Self as nnn::NNNewType>::Error::MaxLength) } }}
            },
            Self::MaxLengthOrEq(ref val) => {
                parse_quote! {{ if !(value.len() <= #val) { return Err(<Self as nnn::NNNewType>::Error::MaxLengthOrEq) } }}
            },
            // Numerics
            Self::Min(ref val) => {
                parse_quote! {{ if !(value > #val) { return Err(<Self as nnn::NNNewType>::Error::Min) } }}
            },
            Self::MinOrEq(ref val) => {
                parse_quote! {{ if !(value >= #val) { return Err(<Self as nnn::NNNewType>::Error::MinOrEq) } }}
            },
            Self::Max(ref val) => {
                parse_quote! {{ if !(value < #val) { return Err(<Self as nnn::NNNewType>::Error::Max) } }}
            },
            Self::MaxOrEq(ref val) => {
                parse_quote! {{ if !(value <= #val) { return Err(<Self as nnn::NNNewType>::Error::MaxOrEq) } }}
            },
            Self::Positive => {
                parse_quote! {{
                    // Terrible hack since 0.into() doesn't work for floats
                    if !(value > ::core::convert::Into::<Self::Inner>::into(false)) { return Err(<Self as nnn::NNNewType>::Error::Positive) }
                }}
            },
            Self::Negative => {
                parse_quote! {{
                    // Terrible hack since 0.into() doesn't work for floats
                    if ! (value < ::core::convert::Into::<Self::Inner>::into(false)) { return Err(<Self as nnn::NNNewType>::Error::Negative) }
                }}
            },
            // Float specifics
            Self::Finite => {
                parse_quote! {{ if ! value.is_finite() { return Err(<Self as nnn::NNNewType>::Error::Finite) } }}
            },
            Self::NotInfinite => {
                parse_quote! {{ if value.is_infinite() { return Err(<Self as nnn::NNNewType>::Error::NotInfinite) } }}
            },
            Self::NotNAN => {
                parse_quote! {{ if value.is_nan() { return Err(<Self as nnn::NNNewType>::Error::NotNAN) } }}
            },
            // String specifics
            Self::Regex(ref regex) => {
                let condition: syn::Block = match *regex {
                    RegexInput::Path(ref path) => {
                        parse_quote! {{ ! #path.is_match(&value) }}
                    },
                    RegexInput::StringLiteral(ref lit) => {
                        let err = format!("Invalid Regex`{}`.", lit.value());
                        parse_quote! {{
                            static REGEX_TO_MATCH: ::std::sync::LazyLock<::regex::Regex> = ::std::sync::LazyLock::new(|| ::regex::Regex::new(&#lit).expect(#err));
                            ! REGEX_TO_MATCH.is_match(&value)
                        }}
                    },
                };
                parse_quote! {{
                    if #condition { return Err(<Self as nnn::NNNewType>::Error::Regex) }
                }}
            },
            // Commons
            Self::Exactly(ref val) => {
                parse_quote! {{
                    #[allow(clippy::float_cmp, reason = "Allows transparency between signed numbers and floats.")]
                    if value != #val { return Err(<Self as nnn::NNNewType>::Error::Exactly) }
                }}
            },
            Self::OneOf(ref candidates) => {
                parse_quote! {{
                    #[allow(clippy::float_cmp, reason = "Allows transparency between signed numbers and floats.")]
                    if !(#candidates).iter().any(|candidate| value == *candidate) { return Err(<Self as nnn::NNNewType>::Error::OneOf) }
                }}
            },
            Self::Custom {
                ref check,
                ref error,
            } => {
                let error_name = &error.ident;
                if matches!(error.fields, syn::Fields::Unit) {
                    match *check {
                        CustomFunction::Block(ref block) => parse_quote! {{
                            if !#block { return Err(<Self as nnn::NNNewType>::Error::#error_name) }
                        }},
                        CustomFunction::Path(ref func) => parse_quote! {{
                            if !#func(&value) { return Err(<Self as nnn::NNNewType>::Error::#error_name) }
                        }},
                        CustomFunction::Closure(ref expr_closure) => {
                            parse_quote! {{
                                if !(#expr_closure)(&value) { return Err(<Self as nnn::NNNewType>::Error::#error_name) }
                            }}
                        },
                    }
                } else {
                    match *check {
                        CustomFunction::Block(ref block) => parse_quote! {{
                            if let Err(err) = #block { return Err(<Self as nnn::NNNewType>::Error::#error_name(err)) }
                        }},
                        CustomFunction::Path(ref func) => parse_quote! {{
                            if let Err(err) = #func(&value) { return Err(<Self as nnn::NNNewType>::Error::#error_name(err)) }
                        }},
                        CustomFunction::Closure(ref expr_closure) => {
                            parse_quote! {{
                                if let Err(err) = (#expr_closure)(&value) { return Err(<Self as nnn::NNNewType>::Error::#error_name(err)) }
                            }}
                        },
                    }
                }
            },
            Self::Messaged { ref validator, .. } => validator.check(_ctx),
            Self::Predicate {
                ref check,
                ref variant,
                ..
            } => match *check {
                CustomFunction::Block(ref block) => parse_quote! {{
                    if !#block { return Err(<Self as nnn::NNNewType>::Error::#variant) }
                }},
                CustomFunction::Path(ref func) => parse_quote! {{
                    if !#func(&value) { return Err(<Self as nnn::NNNewType>::Error::#variant) }
                }},
                CustomFunction::Closure(ref expr_closure) => {
                    parse_quote! {{
                        if !(#expr_closure)(&value) { return Err(<Self as nnn::NNNewType>::Error::#variant) }
                    }}
                },
            },
        }
    }

    pub(crate) fn display_arm(&self, ctx: &crate::Context) -> Vec<syn::Arm> {
        let type_name = ctx.type_name();
        match *self {
            // Containers
            Self::NotEmpty => {
                let msg = format!("[{type_name}] Value should not be empty.");
                parse_quote! { Self::NotEmpty => write!(fmt, #msg), }
            },
            Self::Each(ref steps) => {
                let steps_fmt =
                    steps.iter().flat_map(|step| step.display_arm(ctx));
                parse_quote! {
                    Self::Each(ref idx, ref inner_err) => write!(fmt, "[{}] Error: '{inner_err}', at index {idx}.", stringify!(#type_name)),
                    #(#steps_fmt)*
                }
            },
            Self::MinLength(ref val) => {
                let msg = format!(
                    "[{type_name}] Length should be greater than {}.",
                    val.to_token_stream()
                );
                parse_quote! { Self::MinLength => fmt.write_str(#msg), }
            },
            Self::MinLengthOrEq(ref val) => {
                let msg = format!(
                    "[{type_name}] Length should be greater or equal to {}.",
                    val.to_token_stream()
                );
                parse_quote! { Self::MinLengthOrEq => fmt.write_str(#msg), }
            },
            Self::Length(ref val) => {
                let msg = format!(
                    "[{type_name}] Length should be exactly {}.",
                    val.to_token_stream()
                );
                parse_quote! { Self::Length => fmt.write_str(#msg), }
            },
            Self::MaxLength(ref val) => {
                let msg = format!(
                    "[{type_name}] Length should be lesser than {}.",
                    val.to_token_stream()
                );
                parse_quote! { Self::MaxLength => fmt.write_str(#msg), }
            },
            Self::MaxLengthOrEq(ref val) => {
                let msg = format!(
                    "[{type_name}] Length should be lesser or equal to {}.",
                    val.to_token_stream()
                );
                parse_quote! { Self::MaxLengthOrEq => fmt.write_str(#msg), }
            },
            // Numerics
            Self::Min(ref val) => {
                let msg = format!(
                    "[{type_name}] Value should be greater than {}.",
                    val.to_token_stream()
                );
                parse_quote! { Self::Min => fmt.write_str(#msg), }
            },
            Self::MinOrEq(ref val) => {
                let msg = format!(
                    "[{type_name}] Value should be greater or equal to {}.",
                    val.to_token_stream()
                );
                parse_quote! { Self::MinOrEq => fmt.write_str(#msg), }
            },
            Self::Max(ref val) => {
                let msg = format!(
                    "[{type_name}] Value should be lesser than {}.",
                    val.to_token_stream()
                );
                parse_quote! { Self::Max => fmt.write_str(#msg), }
            },
            Self::MaxOrEq(ref val) => {
                let msg = format!(
                    "[{type_name}] Value should be lesser or equal to {}.",
                    val.to_token_stream()
                );
                parse_quote! { Self::MaxOrEq => fmt.write_str(#msg), }
            },
            Self::Positive => {
                let msg = format!("[{type_name}] Value should be positive.");
                parse_quote! { Self::Positive => write!(fmt, #msg), }
            },
            Self::Negative => {
                let msg = format!("[{type_name}] Value should be negative.");
                parse_quote! { Self::Negative => write!(fmt, #msg), }
            },
            // Float specifics
            Self::Finite => {
                let msg = format!(
                    "[{type_name}] Value should not be NAN nor infinite."
                );
                parse_quote! { Self::Finite => write!(fmt, #msg), }
            },
            Self::NotInfinite => {
                let msg =
                    format!("[{type_name}] Value should not be infinite.");
                parse_quote! { Self::NotInfinite => write!(fmt, #msg), }
            },
            Self::NotNAN => {
                let msg = format!("[{type_name}] Value should not be NAN.");
                parse_quote! { Self::NotNAN => write!(fmt, #msg), }
            },
            // String specifics
            Self::Regex(ref regex) => {
                let regex_expression_display = match *regex {
                    RegexInput::StringLiteral(ref lit) => {
                        quote::quote! { #lit }
                    },
                    RegexInput::Path(ref path) => {
                        quote::quote! { #path.as_str() }
                    },
                };
                parse_quote! {
                    Self::Regex => write!(fmt, "[{}] Value should match `{}`.", stringify!(#type_name), #regex_expression_display),
                }
            },
            // Commons
            Self::Exactly(ref val) => {
                let msg = format!(
                    "[{type_name}] Value should be exactly {}.",
                    val.to_token_stream()
                );
                parse_quote! { Self::Exactly => fmt.write_str(#msg), }
            },
            Self::OneOf(ref candidates) => {
                let msg = format!(
                    "[{type_name}] Value should be one of {}.",
                    candidates.to_token_stream()
                );
                parse_quote! { Self::OneOf => fmt.write_str(#msg), }
            },
            Self::Custom { ref error, .. } => {
                let error_name = &error.ident;
                if matches!(error.fields, syn::Fields::Unit) {
                    let msg = format!("[{type_name}] {error_name} violated.");
                    parse_quote! { Self::#error_name => write!(fmt, #msg), }
                } else {
                    let msg = format!("[{type_name}] {{}}");
                    parse_quote! { Self::#error_name(ref inner_err) => write!(fmt, #msg, inner_err), }
                }
            },
            Self::Predicate { ref variant, .. } => {
                let msg = format!("[{type_name}] {variant} violated.");
                parse_quote! { Self::#variant => write!(fmt, #msg), }
            },
            Self::Messaged { ref validator, .. } => validator.display_arm(ctx),
        }
    }
}

impl Parse for Validator {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name = input.parse::<syn::Ident>()?;
        let validator = match name.to_string().as_str() {
            // Containers
            "not_empty" => Self::NotEmpty,
            "each" => Self::Each(input.parse_parenthesized::<Self>()?),
            "min_length" => Self::MinLength(input.parse_equal()?),
            "min_length_or_eq" => Self::MinLengthOrEq(input.parse_equal()?),
            "length" => Self::Length(input.parse_equal()?),
            "max_length" => Self::MaxLength(input.parse_equal()?),
            "max_length_or_eq" => Self::MaxLengthOrEq(input.parse_equal()?),
            // Numerics
            "min" => Self::Min(input.parse_equal()?),
            "min_or_eq" => Self::MinOrEq(input.parse_equal()?),
            "exactly" => Self::Exactly(input.parse_equal()?),
            "max" => Self::Max(input.parse_equal()?),
            "max_or_eq" => Self::MaxOrEq(input.parse_equal()?),
            "positive" => Self::Positive,
            "negative" => Self::Negative,
            // Float specifics
            "finite" => Self::Finite,
            "not_infinite" => Self::NotInfinite,
            "not_nan" => Self::NotNAN,
            // String specifics
            "regex" => Self::Regex(input.parse_equal()?),
            // Commons
            "one_of" => Self::OneOf(input.parse_equal()?),
            "custom" => {
                let content;
                syn::parenthesized!(content in input);

                content.require_ident("with")?;
                let check = content.parse_equal()?;

                content.parse::<syn::Token![,]>()?;

                content.require_ident("error")?;
                let error = content.parse_equal::<syn::Variant>()?;

                Self::Custom { check, error }
            },
            "predicate" => {
                let content;
                syn::parenthesized!(content in input);

                content.require_ident("with")?;
                let check = content.parse_equal()?;

                let variant = if content.parse::<syn::Token![,]>().is_ok() {
                    content.require_ident("error_name")?;
                    content.parse_equal::<syn::Ident>()?
                } else {
                    format_ident!("Predicate")
                };

                Self::Predicate { check, variant }
            },
            _ => {
                return Err(syn::Error::new_spanned(
                    name,
                    "Unknown validator.",
                ));
            },
        };

        let validator = if input.peek(syn::Token![=>]) {
            input.parse::<syn::Token![=>]>()?;
            let message = input.parse::<syn::LitStr>()?;
            if message.value().contains(FIELD) && !has_field(&validator) {
                return Err(syn::Error::new_spanned(
                    message,
                    "`{0}` shows the error's field: only a `custom` validator whose error holds one, such as `error = Bad(String)`, has it.",
                ));
            }
            Self::Messaged {
                validator: Box::new(validator),
                message,
            }
        } else {
            validator
        };

        if !input.peek(syn::Token![,]) && !input.is_empty() {
            return Err(input.error("Unexpected token(s)."));
        }

        Ok(validator)
    }
}

/// Where a message shows its error variant's field.
const FIELD: &str = "{0}";

/// Whether `validator` returns an error variant with a field to show.
fn has_field(validator: &Validator) -> bool {
    matches!(
        *validator,
        Validator::Custom {
            error: syn::Variant {
                fields: syn::Fields::Unnamed(_),
                ..
            },
            ..
        }
    )
}
