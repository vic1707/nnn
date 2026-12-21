/* Built-in imports */
extern crate alloc;
use alloc::{
    collections::BTreeSet,
    string::{String, ToString as _},
    vec,
    vec::Vec,
};
/* Crate imports */
use crate::{codegen, utils::syn_ext::SynPathExt as _};
/* Dependencies */
use quote::{format_ident, quote};
use syn::{
    parse::{Parse, ParseStream},
    parse_quote,
};

/// Derives provided by the crate.
/// Most of them are also available via crates like `derive_more`.
/// Providing them so users aren't required to install other crates for trivial derives.
/// Targets default to `_`, which stands for the inner type.
pub(crate) enum NNNDerive {
    Into(Vec<syn::Type>),
    From(Vec<syn::Type>),
    TryFrom(Vec<TryFromTarget>),
    Borrow(Vec<syn::Type>),
    FromStr,
    IntoIterator,
    AsRef(Vec<syn::Type>),
    Deref(Vec<syn::Type>),
}

/// The target, with `_` replaced by the inner type.
fn or_inner<'ty>(
    target: &'ty syn::Type,
    inner: &'ty syn::Type,
) -> &'ty syn::Type {
    if let syn::Type::Infer(_) = *target {
        inner
    } else {
        target
    }
}

/// A `TryFrom` target: a type, and the function that parses it into the
/// inner type when it is written `Type = function`.
pub(crate) struct TryFromTarget {
    ty: syn::Type,
    /// The function, and the error variant its errors go to.
    parser: Option<(syn::Path, syn::Ident)>,
}

impl Parse for TryFromTarget {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let ty = input.parse::<syn::Type>()?;
        let parser = if input.peek(syn::Token![=]) {
            input.parse::<syn::Token![=]>()?;
            let parser = input.parse::<syn::Path>().map_err(|err| {
                syn::Error::new(
                    err.span(),
                    "Expected the path of the parsing function: closures and blocks would end at the closing `>`.",
                )
            })?;
            let variant = parser_variant(&parser)?;
            Some((parser, variant))
        } else {
            None
        };
        Ok(Self { ty, parser })
    }
}

/// The error variant a parsing function's errors go to: its name in
/// `PascalCase`, as validators name theirs.
fn parser_variant(parser: &syn::Path) -> syn::Result<syn::Ident> {
    let ident = &parser.trait_segment()?.ident;
    let text = ident.to_string();
    let name = text
        .trim_start_matches("r#")
        .split('_')
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<String>();
    if !name.starts_with(char::is_alphabetic) {
        return Err(syn::Error::new_spanned(
            ident,
            "Cannot name an error variant after this function: start its name with a letter.",
        ));
    }
    Ok(format_ident!("{name}", span = ident.span()))
}

impl Parse for NNNDerive {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let trait_path = syn::Path::parse_mod_style(input)?;
        match trait_path.item_name()?.as_str() {
            "Into" => Ok(Self::Into(parse_targets(input)?)),
            "From" => Ok(Self::From(parse_targets(input)?)),
            "TryFrom" => Ok(Self::TryFrom(parse_targets(input)?)),
            "Borrow" => Ok(Self::Borrow(parse_targets(input)?)),
            "FromStr" => {
                assert_no_targets(input)?;
                Ok(Self::FromStr)
            },
            "IntoIterator" => {
                assert_no_targets(input)?;
                Ok(Self::IntoIterator)
            },
            "AsRef" => Ok(Self::AsRef(parse_targets(input)?)),
            "Deref" => Ok(Self::Deref(parse_targets(input)?)),
            _ => Err(syn::Error::new_spanned(
                trait_path,
                "Unknown `nnn_derive`.",
            )),
        }
    }
}

impl codegen::Gen for NNNDerive {
    fn gen_impl(
        &self,
        ctx: &crate::Context,
    ) -> impl Iterator<Item = codegen::Implementation> {
        let type_name = ctx.type_name();
        let (impl_generics, ty_generics, where_clause) =
            ctx.generics().split_for_impl();

        let inner: syn::Type = parse_quote! { <Self as nnn::NNNewType>::Inner };

        let impls = match *self {
            Self::Into(ref targets) => targets
                .iter()
                .map(|target| {
                    let target = or_inner(target, &inner);
                    codegen::Implementation::ItemImpl(parse_quote! {
                        impl #impl_generics ::core::convert::Into<#target> for #type_name #ty_generics #where_clause {
                            fn into(self) -> #target {
                                self.0.into()
                            }
                        }
                    })
                })
                .collect(),
            Self::From(ref targets) => {
                // `Self` is the target here.
                let inner: syn::Type = parse_quote! { <#type_name #ty_generics as nnn::NNNewType>::Inner };
                targets
                    .iter()
                    .map(|target| {
                        let target = or_inner(target, &inner);
                        codegen::Implementation::ItemImpl(parse_quote! {
                            impl #impl_generics ::core::convert::From<#type_name #ty_generics> for #target #where_clause {
                                fn from(value: #type_name #ty_generics) -> #target {
                                    value.0.into()
                                }
                            }
                        })
                    })
                    .collect()
            },
            Self::Borrow(ref targets) => targets
                .iter()
                .map(|target| {
                    let target = or_inner(target, &inner);
                    codegen::Implementation::ItemImpl(parse_quote! {
                        impl #impl_generics ::core::borrow::Borrow<#target> for #type_name #ty_generics #where_clause {
                            fn borrow(&self) -> &#target {
                                &self.0
                            }
                        }
                    })
                })
                .collect(),
            Self::TryFrom(ref targets) => {
                let mut variants = BTreeSet::new();
                let mut impls = Vec::new();
                for target in targets {
                    let ty = or_inner(&target.ty, &inner);
                    let prepared = match target.parser {
                        None => quote! { value.into() },
                        Some((ref parser, ref variant)) => {
                            if variants.insert(variant) {
                                impls.push(codegen::Implementation::ErrorVariant(
                                    parse_quote! { #variant(String) },
                                ));
                                impls.push(codegen::Implementation::ErrorDisplayArm(vec![parse_quote! {
                                    Self::#variant(ref message) => fmt.write_str(message),
                                }]));
                            }
                            quote! {
                                #parser(value).map_err(|err| {
                                    <Self as nnn::NNNewType>::Error::#variant(err.to_string())
                                })?
                            }
                        },
                    };
                    impls.push(codegen::Implementation::ItemImpl(parse_quote! {
                        impl #impl_generics ::core::convert::TryFrom<#ty> for #type_name #ty_generics #where_clause {
                            type Error = <Self as nnn::NNNewType>::Error;
                            fn try_from(value: #ty) -> Result<Self, Self::Error> {
                                <Self as nnn::NNNewType>::try_new(#prepared)
                            }
                        }
                    }));
                }
                impls
            },
            Self::FromStr => {
                let parse_err_name = format_ident!("{type_name}ParseError");
                vec![
                    codegen::Implementation::Enum(parse_quote! {
                        #[derive(Debug, Clone, PartialEq, Eq)]
                        #[non_exhaustive]
                        pub enum #impl_generics #parse_err_name #where_clause {
                            InnerParse(<<#type_name as nnn::NNNewType>::Inner as ::core::str::FromStr>::Err),
                            Validation(<#type_name as nnn::NNNewType>::Error),
                        }
                    }),
                    codegen::Implementation::ItemImpl(parse_quote! {
                        impl #impl_generics ::core::fmt::Display for #parse_err_name #ty_generics #where_clause {
                            fn fmt(&self, fmt: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                                match *self {
                                    #parse_err_name::InnerParse(ref err) => {
                                        write!(fmt, "Failed to parse {}'s inner: {err:?}.", stringify!(#type_name))
                                    },
                                    #parse_err_name::Validation(ref err) => {
                                        write!(fmt, "Failed to validate parsed: {err}.")
                                    },
                                }
                            }
                        }
                    }),
                    codegen::Implementation::ItemImpl(parse_quote! {
                        impl #impl_generics ::core::error::Error for #parse_err_name #ty_generics #where_clause {}
                    }),
                    codegen::Implementation::ItemImpl(parse_quote! {
                        impl #impl_generics ::core::str::FromStr for #type_name #ty_generics #where_clause {
                            type Err = #parse_err_name;

                            fn from_str(input: &str) -> ::core::result::Result<Self, Self::Err> {
                                <Self as nnn::NNNewType>::try_new(
                                    input.parse().map_err(#parse_err_name::InnerParse)?
                                ).map_err(#parse_err_name::Validation)
                            }
                        }
                    }),
                ]
            },
            Self::IntoIterator => {
                let lifetime: syn::GenericParam = parse_quote! { '__iter_ref };
                let generics_with_lifetime = {
                    let mut generics = ctx.generics().clone();
                    generics.params.push(lifetime.clone());
                    generics
                };

                vec![
                    codegen::Implementation::ItemImpl(parse_quote! {
                        impl #impl_generics ::core::iter::IntoIterator for #type_name #ty_generics #where_clause {
                            type Item = <<Self as nnn::NNNewType>::Inner as ::core::iter::IntoIterator>::Item;
                            type IntoIter = <<Self as nnn::NNNewType>::Inner as ::core::iter::IntoIterator>::IntoIter;

                            fn into_iter(self) -> Self::IntoIter {
                                self.0.into_iter()
                            }
                        }
                    }),
                    codegen::Implementation::ItemImpl(parse_quote! {
                        impl #generics_with_lifetime ::core::iter::IntoIterator for &#lifetime #type_name #ty_generics #where_clause {
                            type Item = <&#lifetime <#type_name #ty_generics as nnn::NNNewType>::Inner as ::core::iter::IntoIterator>::Item;
                            type IntoIter = <&#lifetime <#type_name #ty_generics as nnn::NNNewType>::Inner as ::core::iter::IntoIterator>::IntoIter;

                            fn into_iter(self) -> Self::IntoIter {
                                self.0.iter()
                            }
                        }
                    }),
                ]
            },
            Self::AsRef(ref targets) => targets
                .iter()
                .map(|target| {
                    let target = or_inner(target, &inner);
                    codegen::Implementation::ItemImpl(parse_quote! {
                        impl #impl_generics ::core::convert::AsRef<#target> for #type_name #ty_generics #where_clause {
                            fn as_ref(&self) -> &#target {
                                &self.0
                            }
                        }
                    })
                })
                .collect(),
            Self::Deref(ref targets) => targets
                .iter()
                .map(|target| {
                    let target = or_inner(target, &inner);
                    codegen::Implementation::ItemImpl(parse_quote! {
                        impl #impl_generics ::core::ops::Deref for #type_name #ty_generics #where_clause {
                            type Target = #target;
                            fn deref(&self) -> &Self::Target {
                                &self.0
                            }
                        }
                    })
                })
                .collect(),
        };

        impls.into_iter()
    }
}

/// The trait's targets, `<A, B>`, or `_` (the inner type) without `<>`.
/// `syn`'s generic arguments can't hold `TryFrom`'s `&str = parse`.
fn parse_targets<T: Parse>(input: ParseStream) -> syn::Result<Vec<T>> {
    if input.peek(syn::token::Paren) {
        return Err(input.error(
            "Trait isn't allowed to take parenthesized generics arguments.",
        ));
    }
    if !input.peek(syn::Token![<]) {
        return Ok(vec![parse_quote! { _ }]);
    }
    let open = input.parse::<syn::Token![<]>()?;
    let mut targets = Vec::new();
    while !input.peek(syn::Token![>]) {
        targets.push(input.parse::<T>()?);
        if input.parse::<Option<syn::Token![,]>>()?.is_none() {
            break;
        }
    }
    let close = input.parse::<syn::Token![>]>()?;
    if targets.is_empty() {
        return Err(syn::Error::new_spanned(
            quote! { #open #close },
            "Please provide generics arguments, or omit the '<>' for the default derive.",
        ));
    }
    Ok(targets)
}

fn assert_no_targets(input: ParseStream) -> syn::Result<()> {
    if input.peek(syn::Token![<]) || input.peek(syn::token::Paren) {
        return Err(
            input.error("Trait isn't allowed to take generics arguments.")
        );
    }
    Ok(())
}
