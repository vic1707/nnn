/* Built-in imports */
extern crate alloc;
use alloc::{boxed::Box, format, string::ToString as _};
use core::iter;
/* Crate imports */
use super::Validator;
use crate::{codegen, utils::syn_ext::SynPathExt as _};
/* Dependencies */
use quote::ToTokens as _;
use syn::{
    parse::{Parse, ParseStream},
    parse_quote,
    spanned::Spanned as _,
};

pub(crate) enum Derive {
    Eq(syn::Path),
    Ord(syn::Path),
    /// The derive's path without generics, and the type to deserialize
    /// from instead of the inner type: `Deserialize<String>`.
    Deserialize(syn::Path, Option<Box<syn::Type>>),
    /// A derive that will be passed down transparently.
    Transparent(syn::Path),
}

impl Parse for Derive {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let trait_path = syn::Path::parse(input)?;
        match trait_path.item_name()?.as_str() {
            // Special cases
            "Eq" => Ok(Self::Eq(trait_path)),
            "Ord" => Ok(Self::Ord(trait_path)),
            "Deserialize" => {
                let (path, source) = split_source(trait_path)?;
                Ok(Self::Deserialize(path, source))
            },
            // Forbidden derives
            derive_more @ ("Add" | "AddAssign" | "Constructor" | "Div"
            | "DivAssign" | "From" | "FromStr" | "Mul"
            | "MulAssign" | "Neg" | "Rem" | "RemAssign"
            | "Shl" | "ShlAssign" | "Shr" | "ShrAssign"
            | "Sub" | "SubAssign" | "Sum") => Err(syn::Error::new_spanned(
                trait_path,
                format!(
                    "Deriving `{derive_more}` results in a possible bypass of the validators and sanitizers and is therefore forbidden."
                ),
            )),
            "Default" => Err(syn::Error::new_spanned(
                trait_path,
                "To derive the `Default` trait, use the `default` or `default = ..` argument.",
            )),
            _ => Ok(Self::Transparent(trait_path)),
        }
    }
}

impl codegen::Gen for Derive {
    fn gen_impl(
        &self,
        ctx: &crate::Context,
    ) -> impl Iterator<Item = codegen::Implementation> {
        let is_nan_excluded_for_floats = ctx
            .args()
            .validators
            .iter()
            .any(Validator::excludes_float_nan);

        iter::once(match *self {
            Self::Eq(ref path) => {
                if is_nan_excluded_for_floats {
                    let type_name = ctx.type_name();
                    let (impl_generics, ty_generics, where_clause) =
                        ctx.generics().split_for_impl();
                    codegen::Implementation::ItemImpl(parse_quote! {
                        impl #impl_generics #path for #type_name #ty_generics #where_clause {}
                    })
                } else {
                    codegen::Implementation::Attribute(
                        parse_quote! { #[derive(#path)] },
                    )
                }
            },
            Self::Ord(ref path) => {
                if is_nan_excluded_for_floats {
                    let type_name = ctx.type_name();
                    let (impl_generics, ty_generics, where_clause) =
                        ctx.generics().split_for_impl();
                    let panic_msg = format!(
                        "{type_name}::cmp() panicked, because partial_cmp() returned None. Could it be that you're using unsafe {type_name}::new_unchecked() ?"
                    );
                    codegen::Implementation::ItemImpl(parse_quote! {
                        #[expect(clippy::derive_ord_xor_partial_ord, reason = "Manual impl when involving floats.")]
                        impl #impl_generics #path for #type_name #ty_generics #where_clause {
                            fn cmp(&self, other: &Self) -> ::core::cmp::Ordering {
                                self.partial_cmp(other)
                                    .unwrap_or_else(|| panic!(#panic_msg))
                            }
                        }
                    })
                } else {
                    codegen::Implementation::Attribute(
                        parse_quote! { #[derive(#path)] },
                    )
                }
            },
            Self::Deserialize(ref path, None) => {
                codegen::Implementation::Attribute(parse_quote! {
                    #[derive(#path)]
                    #[serde(try_from = "<Self as nnn::NNNewType>::Inner")]
                })
            },
            Self::Deserialize(ref path, Some(ref source)) => {
                let source = source_literal(source);
                codegen::Implementation::Attribute(parse_quote! {
                    #[derive(#path)]
                    #[serde(try_from = #source)]
                })
            },
            Self::Transparent(ref path) => {
                let source =
                    ctx.args().derives.iter().find_map(
                        |derive| match *derive {
                            Self::Deserialize(_, Some(ref source)) => {
                                Some(source)
                            },
                            _ => None,
                        },
                    );
                match source {
                    // The schema describes what is deserialized. The helper
                    // attribute follows the derive that introduces it.
                    Some(source)
                        if path
                            .item_name()
                            .is_ok_and(|name| name == "JsonSchema") =>
                    {
                        let source = source_literal(source);
                        codegen::Implementation::Attribute(parse_quote! {
                            #[derive(#path)]
                            #[schemars(with = #source)]
                        })
                    },
                    _ => codegen::Implementation::Attribute(
                        parse_quote! { #[derive(#path)] },
                    ),
                }
            },
        })
    }
}

/// `source` as the string serde and schemars attributes take.
fn source_literal(source: &syn::Type) -> syn::LitStr {
    syn::LitStr::new(&source.to_token_stream().to_string(), source.span())
}

/// `Deserialize<Source>` as the derive's path, and `Source`.
fn split_source(
    mut path: syn::Path,
) -> syn::Result<(syn::Path, Option<Box<syn::Type>>)> {
    let Some(segment) = path.segments.last_mut() else {
        return Ok((path, None));
    };
    let arguments =
        core::mem::replace(&mut segment.arguments, syn::PathArguments::None);
    let source = match arguments {
        syn::PathArguments::None => None,
        syn::PathArguments::AngleBracketed(ref args) => match args.args.first()
        {
            Some(syn::GenericArgument::Type(source))
                if args.args.len() == 1 =>
            {
                Some(Box::new(source.clone()))
            },
            _ => {
                return Err(syn::Error::new_spanned(
                    args,
                    "`Deserialize` takes one type to deserialize from, such as `Deserialize<String>`.",
                ));
            },
        },
        syn::PathArguments::Parenthesized(ref args) => {
            return Err(syn::Error::new_spanned(
                args,
                "`Deserialize` takes one type to deserialize from, such as `Deserialize<String>`.",
            ));
        },
    };
    Ok((path, source))
}
