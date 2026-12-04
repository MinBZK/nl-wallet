use proc_macro2::Span;
use proc_macro2::TokenStream;
use quote::ToTokens;
use quote::quote;
use syn::AttrStyle;
use syn::Attribute;
use syn::Block;
use syn::Data;
use syn::DataEnum;
use syn::DataStruct;
use syn::DeriveInput;
use syn::Error;
use syn::Field;
use syn::Fields;
use syn::Ident;
use syn::ImplItem;
use syn::ImplItemFn;
use syn::Item;
use syn::ItemFn;
use syn::ItemImpl;
use syn::Meta;
use syn::MetaList;
use syn::Path;
use syn::Result;
use syn::Signature;
use syn::Variant;
use syn::Visibility;
use syn::parse_macro_input;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::token::Comma;

const CATEGORY: &str = "category";

const CRITICAL: &str = "critical";
const EXPECTED: &str = "expected";
const IMPOSSIBLE: &str = "impossible";
const PD: &str = "pd";
const DEFER: &str = "defer";

/// Attribute macro to classify errors and report to Sentry.
/// This macro can be set on `fn` and `impl` blocks.
/// Setting this macro on an `impl` block is the same as setting this on all `fn`s in the impl block.
#[proc_macro_attribute]
pub fn sentry_capture_error(_attr: proc_macro::TokenStream, item: proc_macro::TokenStream) -> proc_macro::TokenStream {
    match syn::parse::<Item>(item) {
        Ok(item) => expand_sentry_capture_error(item),
        Err(err) => err.to_compile_error(),
    }
    .into()
}

/// Generate code for a parsed [`Item`].
/// Returns a [`TokenStream`] with the transformed item, or a compile error for unsupported item kinds.
fn expand_sentry_capture_error(item: Item) -> TokenStream {
    match item {
        Item::Fn(item_fn) => sentry_capture_error_fn(item_fn),
        Item::Impl(item_impl) => sentry_capture_error_impl_block(item_impl),
        item => {
            let mut token_stream = Error::new(item.span(), "attribute macro `sentry_capture_error` not supported here")
                .into_compile_error();
            // Copy the original item, to prevent new/other compilation errors
            item.to_tokens(&mut token_stream);
            token_stream
        }
    }
}

/// Generate code for a `fn`.
fn sentry_capture_error_fn(ItemFn { attrs, vis, sig, block }: ItemFn) -> TokenStream {
    let defaultness = None;
    sentry_capture_error_function(&attrs, &vis, defaultness, &sig, &block)
}

/// Generate code for functions, can be used both for regular functions and associated functions.
fn sentry_capture_error_function(
    attrs: &[Attribute],
    vis: &Visibility,
    defaultness: Option<syn::token::Default>,
    sig: &Signature,
    block: &Block,
) -> TokenStream {
    // Keep `?` and explicit returns inside the wrapped body so they cannot bypass error capture.
    let wrapped_block = if sig.asyncness.is_some() {
        quote! { (async #block).await }
    } else {
        quote! { (|| #block)() }
    };

    quote! {
        #(#attrs)* #vis #defaultness #sig {
            Result::inspect_err(#wrapped_block, ::error_category::sentry::classify_mask_and_capture)
        }
    }
}

/// Generate code for an `impl` block.
fn sentry_capture_error_impl_block(
    ItemImpl {
        attrs,
        defaultness,
        unsafety,
        impl_token,
        generics,
        trait_,
        self_ty,
        brace_token: _brace_token,
        items,
    }: ItemImpl,
) -> TokenStream {
    // Handle all functions
    let items = items
        .into_iter()
        .map(|item| match item {
            ImplItem::Fn(item_fn) => sentry_capture_error_impl_fn(item_fn),
            item => item.into_token_stream(),
        })
        .collect::<Vec<_>>();
    match trait_ {
        Some((not_, path_, for_)) => quote! {
            #(#attrs)*
            #defaultness #unsafety #impl_token #generics #not_ #path_ #for_ #self_ty {
                #(#items)*
            }
        },
        None => quote! {
            #(#attrs)*
            #defaultness #unsafety #impl_token #generics #self_ty {
                #(#items)*
            }
        },
    }
}

/// Generate code for an associated `fn`.
fn sentry_capture_error_impl_fn(
    ImplItemFn {
        attrs,
        vis,
        defaultness,
        sig,
        block,
    }: ImplItemFn,
) -> TokenStream {
    sentry_capture_error_function(&attrs, &vis, defaultness, &sig, &block)
}

/// Derive `error_category::ErrorCategory` for Error types.
///
/// Errors can be classified using the `category` attribute, which can have the following values:
///
/// - `expected`: This is an expected error and does not need to be reported.
/// - `critical`: This is a critical error that must be reported.
/// - `pd`: This is a critical error that must be reported, but the contents may contain privacy-sensitive data.
/// - `defer`: Analysis of categorization is deferred to one of the fields of this variant.
/// - `impossible`: This is an impossible error and should never be found by `sentry_capture_error`. This error category
///   can be used in place of a panic.
///
/// The `category` attribute for enums can be set on the `enum` variants, or on the `enum` to set a default for variants
/// that are not annotated.
///
/// A flat error hierarchy may look like this:
///
/// ```
/// # use std::io::{self, ErrorKind};
/// # use error_category::Category;
/// # use error_category::ErrorCategory;
/// # struct Attribute;
/// #[derive(ErrorCategory)]
/// #[category(expected)] // default category
/// enum AttributeError {
///     #[category(pd)]
///     UnexpectedAttributes(Vec<Attribute>),
///     #[category(critical)]
///     IoError(io::Error),
///     NotFound, // default applies here
/// }
///
/// assert_eq!(
///     AttributeError::UnexpectedAttributes(vec![]).category(),
///     Category::PersonalData
/// );
/// assert_eq!(
///     AttributeError::IoError(io::Error::new(ErrorKind::PermissionDenied, "")).category(),
///     Category::Critical
/// );
/// assert_eq!(AttributeError::NotFound.category(), Category::Expected);
/// ```
///
/// For nested Error hierarchies, the `defer` category can be used to defer the decision lower in the hierarchy, for
/// example:
///
/// ```
/// # use std::io;
/// # use error_category::Category;
/// # use error_category::ErrorCategory;
/// # struct Attribute;
/// # #[derive(ErrorCategory)]
/// # enum AttributeError {
/// #   #[category(pd)]
/// #   UnexpectedAttributes(Vec<Attribute>),
/// #   #[category(critical)]
/// #   IoError(io::Error),
/// #   #[category(expected)]
/// #   NotFound(String)
/// # }
/// #[derive(ErrorCategory)]
/// enum Error {
///     #[category(defer)]
///     Attribute(AttributeError),
/// }
/// ```
///
/// When an enum variant that uses `#[category(defer)]` contains multiple fields, the `defer` attribute must be used
/// to mark the field containing the nested error.
///
/// ```
/// # use std::io;
/// # use error_category::Category;
/// # use error_category::ErrorCategory;
/// # struct Attribute;
/// # #[derive(ErrorCategory)]
/// # enum AttributeError {
/// #   #[category(pd)]
/// #   UnexpectedAttributes(Vec<Attribute>),
/// #   #[category(critical)]
/// #   IoError(io::Error),
/// #   #[category(expected)]
/// #   NotFound(String),
/// # }
/// #[derive(ErrorCategory)]
/// enum Error {
///     #[category(defer)]
///     Attribute {
///         msg: String,
///         #[defer]
///         cause: AttributeError,
///     },
/// }
/// ```
///
/// `ErrorCategory` can also be derived for structs, as shown in the following example:
///
/// ```
/// # use std::io;
/// # use error_category::Category;
/// # use error_category::ErrorCategory;
/// # struct Attribute;
/// # #[derive(ErrorCategory)]
/// # enum AttributeError {
/// #   #[category(pd)]
/// #   UnexpectedAttributes(Vec<Attribute>),
/// #   #[category(critical)]
/// #   IoError(io::Error),
/// #   #[category(expected)]
/// #   NotFound(String),
/// # }
/// #[derive(ErrorCategory)]
/// #[category(defer)]
/// struct Error {
///     msg: String,
///     #[defer]
///     cause: AttributeError,
/// }
/// ```
#[proc_macro_derive(ErrorCategory, attributes(category, defer))]
pub fn error_category(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    expand_error_category(input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn expand_error_category(input: DeriveInput) -> Result<TokenStream> {
    let body = match input.data {
        Data::Enum(ref data) => expand_enum(&input, data),
        Data::Struct(ref data) => expand_struct(&input, data),
        Data::Union(ref data) => Err(Error::new(
            data.union_token.span(),
            "`ErrorCategory` can not be derived for unions",
        )),
    }?;

    let name = input.ident;

    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let expanded = quote! {
        #[automatically_derived]
        impl #impl_generics ::error_category::ErrorCategory for #name #type_generics #where_clause {
            fn category(&self) -> ::error_category::Category {
                #body
            }
        }
    };

    Ok(expanded)
}

/// Generate code for the implementation of `ErrorCategory` for the given `enum_data`.
fn expand_enum(input: &DeriveInput, enum_data: &DataEnum) -> Result<TokenStream> {
    let default_category = find_list_attribute(&input.attrs, CATEGORY);
    let (variants, errors): (Vec<_>, Vec<_>) = enum_data
        .variants
        .iter()
        .map(|variant| enum_variant_category(default_category, variant))
        .partition(Result::is_ok);
    if errors.is_empty() {
        let variants = variants.into_iter().map(Result::unwrap);
        Ok(quote! {
            match self {
                #(#variants),*
            }
        })
    } else {
        // Combine multiple syn::Errors into a single syn::Error.
        // unwrap is safe here because of is_empty check above
        let error = errors
            .into_iter()
            .map(Result::unwrap_err)
            .reduce(|mut acc, item| {
                acc.combine(item);
                acc
            })
            .unwrap();
        Err(error)
    }
}

/// Generate code for the implementation of `ErrorCategory` for the given `struct_data`.
fn expand_struct(input: &DeriveInput, struct_data: &DataStruct) -> Result<TokenStream> {
    let name = &input.ident;
    let category = find_list_attribute(&input.attrs, CATEGORY).ok_or(Error::new(
        input.span(),
        format!("expected `{CATEGORY}` attribute on struct `{name}`"),
    ))?;

    let category_code = category_code(category)?;
    let cat = category.tokens.to_string();
    match cat.as_str() {
        CRITICAL | EXPECTED | PD | IMPOSSIBLE => Ok(quote! { #category_code }),
        DEFER => {
            let category_defer_pattern = category_defer_pattern(name.span(), &struct_data.fields)?;
            Ok(quote! {
                let #name #category_defer_pattern = self;
                #category_code
            })
        }
        _ => Err(Error::new(category.tokens.span(), invalid_category_error(&cat)))?,
    }
}

/// Generate code for this enum  `variant`.
fn enum_variant_category(default_category: Option<&MetaList>, variant: &Variant) -> Result<TokenStream> {
    let category = find_list_attribute(&variant.attrs, CATEGORY)
        .or(default_category)
        .ok_or(Error::new(
            variant.ident.span(),
            format!("enum variant is missing `{CATEGORY}` attribute"),
        ))?;

    let variant_pattern = enum_variant_category_pattern(variant, category)?;
    let variant_code = category_code(category)?;
    Ok(quote! { #variant_pattern => #variant_code })
}

/// Find the [`MetaList`] attribute in `attrs` with the given `name`.
fn find_list_attribute<'a>(attrs: &'a [Attribute], name: &str) -> Option<&'a MetaList> {
    attrs
        .iter()
        .filter(|a| matches!(a.style, AttrStyle::Outer))
        .flat_map(|a| {
            if let Meta::List(list) = &a.meta {
                list.into()
            } else {
                None
            }
        })
        .find(|a| path_equals(&a.path, name))
}

/// Generate a [`TokenStream`] match pattern for the enum `variant` based on the `category`.
fn enum_variant_category_pattern(variant: &Variant, category: &MetaList) -> Result<TokenStream> {
    let cat = category.tokens.to_string();
    let pattern = match cat.as_str() {
        CRITICAL | EXPECTED | PD | IMPOSSIBLE => variant_pattern(&variant.fields),
        DEFER => category_defer_pattern(variant.ident.span(), &variant.fields)?,
        _ => Err(Error::new(category.tokens.span(), invalid_category_error(&cat)))?,
    };

    let name = &variant.ident;
    Ok(quote! { Self::#name #pattern })
}

/// Generate a [`TokenStream`] that represents a pattern match for a struct with the given `fields`, that ignores the
/// fields. This function supports unit, named and tuple structs with 0, 1, or multiple fields.
/// It returns the pattern without the struct or enum variant name, e.g.: `(_, _)`, `{ .. }`, `()`, `{}`,
fn variant_pattern(fields: &Fields) -> TokenStream {
    match fields {
        Fields::Named(fields) => {
            if fields.named.is_empty() {
                quote! { {} }
            } else {
                quote! { { .. } }
            }
        }
        Fields::Unnamed(fields) => {
            let fields = fields.unnamed.iter().map(|f| Ident::new("_", f.span()));
            quote! { ( #(#fields),* ) }
        }
        Fields::Unit => {
            quote! {}
        }
    }
}

/// Generate a [`TokenStream`] that represents a pattern match for a struct with the given `fields`, extracting the
/// defer field. This function supports named and tuple structs with one or more fields.
/// It returns the pattern without the struct or enum variant name, e.g. `(defer, _)`, `{ field_1: defer, .. }`
fn category_defer_pattern(span: Span, fields: &Fields) -> Result<TokenStream> {
    let result = match fields {
        Fields::Named(fields) => {
            let (_index, defer_field) = find_defer_field(span, &fields.named)?;
            let defer_field = defer_field.ident.clone();
            if fields.named.len() == 1 {
                quote! { { #defer_field: defer } }
            } else {
                quote! { { #defer_field: defer, .. } }
            }
        }
        Fields::Unnamed(fields) => {
            let (index, _defer_field) = find_defer_field(span, &fields.unnamed)?;
            let fields = fields.unnamed.iter().enumerate().map(|(i, f)| {
                let pattern = if i == index { DEFER } else { "_" };
                Ident::new(pattern, f.span())
            });
            quote! { ( #(#fields),* ) }
        }
        Fields::Unit => Err(Error::new(
            span,
            "`#[category(defer)]` is not supported on unit variants",
        ))?,
    };
    Ok(result)
}

/// Generate an expression for the given `category`.
fn category_code(category: &MetaList) -> Result<TokenStream> {
    let cat = category.tokens.to_string();
    let result = match cat.as_str() {
        CRITICAL => quote! { ::error_category::Category::Critical },
        EXPECTED => quote! { ::error_category::Category::Expected },
        PD => quote! { ::error_category::Category::PersonalData },
        DEFER => quote! { ::error_category::ErrorCategory::category(defer) },
        IMPOSSIBLE => quote! { ::error_category::Category::Impossible },
        _ => Err(Error::new(category.tokens.span(), invalid_category_error(&cat)))?,
    };

    Ok(result)
}

/// Construct error message for invalid category `cat`.
fn invalid_category_error(cat: &str) -> String {
    format!(
        "expected any of {:?}, got {:?}",
        vec![EXPECTED, CRITICAL, PD, DEFER, IMPOSSIBLE],
        cat
    )
}

/// Find the [`Field`] together with its index in `fields` to defer into.
/// When there is only a single field, that field is selected.
/// When there are multiple fields, select the single field which is marked by the `#[defer]` attribute.
/// Returns an Error when no single field is found.
fn find_defer_field(span: Span, fields: &Punctuated<Field, Comma>) -> Result<(usize, &Field)> {
    match fields.len() {
        0 => Err(Error::new(span, "expected a field to defer into, found none")),
        1 => Ok((0, &fields[0])),
        _ => {
            let deferred_fields: Vec<(usize, &Field)> = fields
                .iter()
                .enumerate()
                .filter(|(_index, field)| find_path_attribute(&field.attrs, DEFER).is_some())
                .collect();

            match deferred_fields.len() {
                0 => Err(Error::new(
                    span,
                    "expected `#[defer]` attribute to identify the field to defer into, found none",
                )),
                1 => Ok(deferred_fields[0]),
                _ => Err(Error::new(
                    span,
                    format!(
                        "expected a single `#[defer]` attribute to identify the field to defer into, found {}",
                        deferred_fields.len()
                    ),
                )),
            }
        }
    }
}

/// Find the [`Path`] attribute with the given `name`, if any.
fn find_path_attribute<'a>(attrs: &'a [Attribute], name: &str) -> Option<&'a Path> {
    attrs
        .iter()
        .flat_map(|a| {
            if let Meta::Path(path) = &a.meta {
                path.into()
            } else {
                None
            }
        })
        .find(|path| path_equals(path, name))
}

/// Check whether `path`'s identifier is equal to the `expected` string.
fn path_equals(path: &Path, expected: &str) -> bool {
    path.get_ident()
        .map(|ident| ident.to_string().eq(expected))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use syn::DeriveInput;
    use syn::Item;

    use super::*;

    #[test]
    fn fail_on_uncategorized_field() {
        let input: DeriveInput = syn::parse_quote! {
            enum Error {
                MyError,
            }
        };
        let err = expand_error_category(input).unwrap_err();
        assert_eq!(err.to_string(), "enum variant is missing `category` attribute");
    }

    #[test]
    fn fail_on_invalid_category() {
        let input: DeriveInput = syn::parse_quote! {
            enum Error {
                #[category(invalid)]
                Invalid,
            }
        };
        let err = expand_error_category(input).unwrap_err();
        assert_eq!(
            err.to_string(),
            r#"expected any of ["expected", "critical", "pd", "defer", "impossible"], got "invalid""#
        );
    }

    #[test]
    fn fail_multiple_errors() {
        let input: DeriveInput = syn::parse_quote! {
            enum Error {
                First,
                Second,
            }
        };
        let err = expand_error_category(input).unwrap_err();
        let errors: Vec<Error> = err.into_iter().collect();

        assert_eq!(errors.len(), 2);
        for err in errors {
            assert_eq!(err.to_string(), "enum variant is missing `category` attribute");
        }
    }

    #[test]
    fn fail_on_struct_missing_category() {
        let input: DeriveInput = syn::parse_quote! {
            struct Error {}
        };
        let err = expand_error_category(input).unwrap_err();
        assert_eq!(err.to_string(), "expected `category` attribute on struct `Error`");
    }

    #[test]
    fn fail_on_struct_missing_defer() {
        let input: DeriveInput = syn::parse_quote! {
            #[category(defer)]
            struct Error {
                field_1: String,
                field_2: String,
            }
        };
        let err = expand_error_category(input).unwrap_err();
        assert_eq!(
            err.to_string(),
            "expected `#[defer]` attribute to identify the field to defer into, found none"
        );
    }

    #[test]
    fn fail_on_multiple_defer_attributes() {
        let input: DeriveInput = syn::parse_quote! {
            enum RootError {
                #[category(defer)]
                SingleStruct {
                    #[defer]
                    field_1: SomeError,
                    #[defer]
                    field_2: SomeError,
                },
            }
        };
        let err = expand_error_category(input).unwrap_err();
        assert_eq!(
            err.to_string(),
            "expected a single `#[defer]` attribute to identify the field to defer into, found 2"
        );
    }

    #[test]
    fn fail_on_invalid_defer_empty_struct_variant() {
        let input: DeriveInput = syn::parse_quote! {
            enum Error {
                #[category(defer)]
                SingleStruct {},
            }
        };
        let err = expand_error_category(input).unwrap_err();
        assert_eq!(err.to_string(), "expected a field to defer into, found none");
    }

    #[test]
    fn fail_on_invalid_defer_unit_variant() {
        let input: DeriveInput = syn::parse_quote! {
            enum Error {
                #[category(defer)]
                SingleStruct,
            }
        };
        let err = expand_error_category(input).unwrap_err();
        assert_eq!(
            err.to_string(),
            "`#[category(defer)]` is not supported on unit variants"
        );
    }

    #[test]
    fn fail_on_invalid_defer_empty_tuple_variant() {
        let input: DeriveInput = syn::parse_quote! {
            enum Error {
                #[category(defer)]
                SingleStruct(),
            }
        };
        let err = expand_error_category(input).unwrap_err();
        assert_eq!(err.to_string(), "expected a field to defer into, found none");
    }

    #[test]
    fn fail_on_invalid_defer_tuple_variant_with_multiple_values() {
        let input: DeriveInput = syn::parse_quote! {
            enum Error {
                #[category(defer)]
                SingleStruct(u8, i16),
            }
        };
        let err = expand_error_category(input).unwrap_err();
        assert_eq!(
            err.to_string(),
            "expected `#[defer]` attribute to identify the field to defer into, found none"
        );
    }

    // For tuple variants the macro itself succeeds; the resulting type error (the field
    // type does not implement ErrorCategory) is caught by the compiler, not the macro.
    #[test]
    fn defer_with_single_field_expands_successfully() {
        let input: DeriveInput = syn::parse_quote! {
            enum Error {
                #[category(defer)]
                MyError(SomeType),
            }
        };
        assert!(expand_error_category(input).is_ok());
    }

    #[test]
    fn sentry_fail_on_struct() {
        let item: Item = syn::parse_quote! { struct Foo {} };
        assert!(
            expand_sentry_capture_error(item)
                .to_string()
                .contains("not supported here")
        );
    }

    #[test]
    fn sentry_fail_on_enum() {
        let item: Item = syn::parse_quote! { enum Foo {} };
        assert!(
            expand_sentry_capture_error(item)
                .to_string()
                .contains("not supported here")
        );
    }

    #[test]
    fn sentry_fail_on_const() {
        let item: Item = syn::parse_quote! { const FOO: u32 = 42; };
        assert!(
            expand_sentry_capture_error(item)
                .to_string()
                .contains("not supported here")
        );
    }

    #[test]
    fn sentry_fail_on_trait() {
        let item: Item = syn::parse_quote! { trait Foo {} };
        assert!(
            expand_sentry_capture_error(item)
                .to_string()
                .contains("not supported here")
        );
    }
}
