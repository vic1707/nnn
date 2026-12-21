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
use quote::format_ident;
use syn::{
    parse::{Parse, ParseStream},
    parse_quote,
};

/// Derives provided by the crate.
/// Most of them are also available via crates like `derive_more`.
/// Providing them so users aren't required to install other crates for trivial derives.
pub(crate) enum NNNDerive {
    Into(Option<syn::AngleBracketedGenericArguments>),
    From(Option<syn::AngleBracketedGenericArguments>),
    TryFrom(Option<Vec<TryFromTarget>>),
    Borrow(Option<syn::AngleBracketedGenericArguments>),
    FromStr,
    IntoIterator,
    AsRef(Option<syn::AngleBracketedGenericArguments>),
    Deref(Option<syn::AngleBracketedGenericArguments>),
}

impl NNNDerive {
    fn default_target(
        &self,
        ctx: &crate::Context,
    ) -> syn::AngleBracketedGenericArguments {
        let type_name = ctx.type_name();
        match *self {
            Self::Into(_)
            | Self::TryFrom(_)
            | Self::Borrow(_)
            | Self::AsRef(_)
            | Self::Deref(_) => {
                parse_quote! { <<Self as nnn::NNNewType>::Inner> }
            },
            Self::From(_) => {
                parse_quote! { <<#type_name as nnn::NNNewType>::Inner> }
            },
            _ => unreachable!(),
        }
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

/// `TryFrom`'s targets, `<A, B = parse_b>`, or none without `<>`. The
/// `=` rules out `syn`'s generic arguments parser.
fn parse_try_from_targets(
    input: ParseStream,
) -> syn::Result<Option<Vec<TryFromTarget>>> {
    if !input.peek(syn::Token![<]) {
        return Ok(None);
    }
    let open = input.parse::<syn::Token![<]>()?;
    let mut targets = Vec::new();
    while !input.peek(syn::Token![>]) {
        targets.push(input.parse::<TryFromTarget>()?);
        if input.parse::<Option<syn::Token![,]>>()?.is_none() {
            break;
        }
    }
    let close = input.parse::<syn::Token![>]>()?;
    if targets.is_empty() {
        return Err(syn::Error::new_spanned(
            quote::quote! { #open #close },
            "Please provide generics arguments, or omit the '<>' for the default derive.",
        ));
    }
    Ok(Some(targets))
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
        let name = syn::Path::parse_mod_style(&input.fork())?.item_name()?;
        if name == "TryFrom" {
            syn::Path::parse_mod_style(input)?;
            return Ok(Self::TryFrom(parse_try_from_targets(input)?));
        }
        let trait_path = syn::Path::parse(input)?;
        match trait_path.item_name()?.as_str() {
            "Into" => {
                let targets = extract_generics_targets(&trait_path)?;
                Ok(Self::Into(targets))
            },
            "From" => {
                let targets = extract_generics_targets(&trait_path)?;
                Ok(Self::From(targets))
            },
            "Borrow" => {
                let targets = extract_generics_targets(&trait_path)?;
                Ok(Self::Borrow(targets))
            },
            "FromStr" => {
                assert_no_generics_params(&trait_path)?;
                Ok(Self::FromStr)
            },
            "IntoIterator" => {
                assert_no_generics_params(&trait_path)?;
                Ok(Self::IntoIterator)
            },
            "AsRef" => {
                let targets = extract_generics_targets(&trait_path)?;
                Ok(Self::AsRef(targets))
            },
            "Deref" => {
                let targets = extract_generics_targets(&trait_path)?;
                Ok(Self::Deref(targets))
            },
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

        let impls = match *self {
            Self::Into(ref targets) => {
                targets
                    .clone()
                    .unwrap_or(self.default_target(ctx))
                    .args
                    .into_iter()
                    // use `_` as if it were `<inner_type>`
                    .map(|arg| {
                        if let syn::GenericArgument::Type(syn::Type::Infer(_)) = arg {
                            self.default_target(ctx).args[0].clone()
                        } else{ arg }
                    })
                    .map(|target| {
                        codegen::Implementation::ItemImpl(parse_quote! {
                            impl #impl_generics ::core::convert::Into<#target> for #type_name #ty_generics #where_clause {
                                fn into(self) -> #target {
                                    self.0.into()
                                }
                            }
                        })
                    })
                    .collect()
            },
            Self::From(ref targets) => {
                targets
                    .clone()
                    .unwrap_or(self.default_target(ctx))
                    .args
                    .into_iter()
                    // use `_` as if it were `<inner_type>`
                    .map(|arg| {
                        if let syn::GenericArgument::Type(syn::Type::Infer(_)) = arg {
                            self.default_target(ctx).args[0].clone()
                        } else{ arg }
                    })
                    .map(|target| {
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
            Self::Borrow(ref targets) => {
                targets
                    .clone()
                    .unwrap_or(self.default_target(ctx))
                    .args
                    .into_iter()
                    // use `_` as if it were `<inner_type>`
                    .map(|arg| {
                        if let syn::GenericArgument::Type(syn::Type::Infer(_)) = arg {
                            self.default_target(ctx).args[0].clone()
                        } else{ arg }
                    })
                    .map(|target| {
                        codegen::Implementation::ItemImpl(parse_quote! {
                            impl #impl_generics ::core::borrow::Borrow<#target> for #type_name #ty_generics #where_clause {
                                fn borrow(&self) -> &#target {
                                    &self.0
                                }
                            }
                        })
                    })
                    .collect()
            },
            Self::TryFrom(ref targets) => {
                let inner: syn::Type =
                    parse_quote! { <Self as nnn::NNNewType>::Inner };
                let mut variants = BTreeSet::new();
                let mut impls = Vec::new();
                for target in targets
                    .iter()
                    .flatten()
                    .map(Some)
                    .chain(targets.is_none().then_some(None))
                {
                    let ty = match target {
                        Some(&TryFromTarget {
                            ty: syn::Type::Infer(_),
                            ..
                        })
                        | None => &inner,
                        Some(target) => &target.ty,
                    };
                    let Some(parsed) =
                        target.and_then(|target| target.parser.as_ref())
                    else {
                        impls.push(codegen::Implementation::ItemImpl(parse_quote! {
                            impl #impl_generics ::core::convert::TryFrom<#ty> for #type_name #ty_generics #where_clause {
                                type Error = <Self as nnn::NNNewType>::Error;
                                fn try_from(value: #ty) -> Result<Self, Self::Error> {
                                    <Self as nnn::NNNewType>::try_new(value.into())
                                }
                            }
                        }));
                        continue;
                    };
                    let (ref parser, ref variant) = *parsed;
                    impls.push(codegen::Implementation::ItemImpl(parse_quote! {
                        impl #impl_generics ::core::convert::TryFrom<#ty> for #type_name #ty_generics #where_clause {
                            type Error = <Self as nnn::NNNewType>::Error;
                            fn try_from(value: #ty) -> Result<Self, Self::Error> {
                                let inner = #parser(value).map_err(|err| {
                                    <Self as nnn::NNNewType>::Error::#variant(err.to_string())
                                })?;
                                <Self as nnn::NNNewType>::try_new(inner)
                            }
                        }
                    }));
                    if variants.insert(variant.clone()) {
                        impls.push(codegen::Implementation::ErrorVariant(
                            parse_quote! { #variant(String) },
                        ));
                        impls.push(codegen::Implementation::ErrorDisplayArm(vec![parse_quote! {
                            Self::#variant(ref message) => fmt.write_str(message),
                        }]));
                    }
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
            Self::AsRef(ref targets) => {
                targets.clone().unwrap_or(self.default_target(ctx))
                    .args
                    .into_iter()
                    // use `_` as if it were `<inner_type>`
                    .map(|arg| {
                        if let syn::GenericArgument::Type(syn::Type::Infer(_)) = arg {
                            self.default_target(ctx).args[0].clone()
                        } else{ arg }
                    })
                    .map(|target| {
                        codegen::Implementation::ItemImpl(parse_quote! {
                            impl #impl_generics ::core::convert::AsRef<#target> for #type_name #ty_generics #where_clause {
                                fn as_ref(&self) -> &#target {
                                    &self.0
                                }
                            }
                        })
                    })
                    .collect()
            },
            Self::Deref(ref targets) => {
                targets
                    .clone()
                    .unwrap_or(self.default_target(ctx))
                    .args
                    .into_iter()
                    // use `_` as if it were `<inner_type>`
                    .map(|arg| {
                        if let syn::GenericArgument::Type(syn::Type::Infer(_)) = arg {
                            self.default_target(ctx).args[0].clone()
                        } else{ arg }
                    })
                    .map(|target| {
                        codegen::Implementation::ItemImpl(parse_quote! {
                            impl #impl_generics ::core::ops::Deref for #type_name #ty_generics #where_clause {
                                type Target = #target;
                                fn deref(&self) -> &Self::Target {
                                    &self.0
                                }
                            }
                        })
                    })
                    .collect()
            },
        };

        impls.into_iter()
    }
}

fn extract_generics_targets(
    trait_path: &syn::Path,
) -> syn::Result<Option<syn::AngleBracketedGenericArguments>> {
    match trait_path.trait_segment().cloned()?.arguments {
        // If no arguments were given to the trait, e.g., "Into" instead of "Into<Target>",
        // we insert the new-type's inner type as the target.
        syn::PathArguments::None => Ok(None),
        syn::PathArguments::AngleBracketed(args) if args.args.is_empty() => {
            Err(syn::Error::new_spanned(
                args,
                "Please provide generics arguments, or omit the '<>' for the default derive.",
            ))
        },
        syn::PathArguments::AngleBracketed(args) => Ok(Some(args)),
        syn::PathArguments::Parenthesized(args) => {
            Err(syn::Error::new_spanned(
                args,
                "Trait isn't allowed to take parenthesized generics arguments.",
            ))
        },
    }
}

fn assert_no_generics_params(trait_path: &syn::Path) -> syn::Result<()> {
    let args = trait_path.trait_segment().cloned()?.arguments;
    match args {
        syn::PathArguments::None => Ok(()),
        _ => Err(syn::Error::new_spanned(
            args,
            "Trait isn't allowed to take generics arguments.",
        )),
    }
}
