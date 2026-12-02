use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, Data, DeriveInput, Fields, Type};

fn field_code(
    ty: &Type,
    value: proc_macro2::TokenStream,
    role: Option<&syn::LitStr>,
) -> proc_macro2::TokenStream {
    let function = |value: proc_macro2::TokenStream| match role {
        Some(role) => quote! { writer.definition_named(#role, #value as usize)?; },
        None => quote! { writer.definition(#value as usize)?; },
    };
    match ty {
        Type::BareFn(_) => function(quote! { *#value }),
        Type::Path(path)
            if path
                .path
                .segments
                .last()
                .is_some_and(|part| part.ident == "Option") =>
        {
            let part = path.path.segments.last().unwrap();
            if let syn::PathArguments::AngleBracketed(arguments) = &part.arguments {
                if let Some(syn::GenericArgument::Type(Type::BareFn(_))) = arguments.args.first() {
                    let encode = function(quote! { *value });
                    return quote! {
                        match #value {
                            Some(value) => { writer.tag("Some"); #encode },
                            None => writer.tag("None"),
                        }
                    };
                }
            }
            if role.is_some() {
                return syn::Error::new_spanned(
                    ty,
                    "Optional definition roles require an explicit function type",
                )
                .to_compile_error();
            }
            quote! { ::sts2_core::causal::CausalHash::causal_feed(#value, writer)?; }
        }
        Type::Path(path)
            if role.is_some()
                && path
                    .path
                    .segments
                    .last()
                    .is_some_and(|part| part.ident == "EffectFn") =>
        {
            function(quote! { *#value })
        }
        _ if role.is_some() => syn::Error::new_spanned(
            ty,
            "Definition roles require an explicit function type or EffectFn",
        )
        .to_compile_error(),
        _ => quote! { ::sts2_core::causal::CausalHash::causal_feed(#value, writer)?; },
    }
}

#[proc_macro_derive(CausalHash, attributes(causal))]
pub fn causal_hash(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let derive_identity = env!("STS2ENV_CAUSAL_DERIVE_HASH");
    let name = &input.ident;
    let mut scope_enter = Vec::new();
    let mut scope_leave = Vec::new();
    for attribute in input
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("causal"))
    {
        match attribute.parse_args::<syn::Meta>() {
            Ok(syn::Meta::NameValue(policy)) if policy.path.is_ident("owner") => {
                let value = policy.value;
                scope_enter.push(quote! { let previous_owner = writer.replace_owner(#value); });
                scope_leave.push(quote! { writer.replace_owner_option(previous_owner); });
            }
            Ok(syn::Meta::NameValue(policy)) if policy.path.is_ident("state") => {
                let value = policy.value;
                scope_enter.push(quote! { let previous_state = writer.replace_state(#value); });
                scope_leave.push(quote! { writer.replace_state_option(previous_state); });
            }
            _ => {
                return syn::Error::new_spanned(attribute, "Unknown causal context policy")
                    .to_compile_error()
                    .into()
            }
        }
    }
    let mut generics = input.generics.clone();
    for parameter in generics.type_params_mut() {
        parameter
            .bounds
            .push(syn::parse_quote!(::sts2_core::causal::CausalHash));
    }
    let (implementation, types, bounds) = generics.split_for_impl();
    let fields = |fields: &Fields, bindings: &[proc_macro2::TokenStream]| {
        fields
            .iter()
            .zip(bindings)
            .enumerate()
            .map(|(index, (field, binding))| {
                let label = field
                    .ident
                    .as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_else(|| index.to_string());
                if field
                    .attrs
                    .iter()
                    .any(|attribute| attribute.path().is_ident("causal"))
                {
                    let attributes = field
                        .attrs
                        .iter()
                        .filter(|attribute| attribute.path().is_ident("causal"));
                    let mut runtime = false;
                    let mut role = None;
                    for attribute in attributes {
                        match attribute.parse_args::<syn::Meta>() {
                            Ok(syn::Meta::Path(policy)) if policy.is_ident("runtime") => {
                                runtime = true
                            }
                            Ok(syn::Meta::NameValue(policy))
                                if policy.path.is_ident("definition") =>
                            {
                                if let syn::Expr::Lit(syn::ExprLit {
                                    lit: syn::Lit::Str(value),
                                    ..
                                }) = policy.value
                                {
                                    role = Some(value);
                                } else {
                                    return syn::Error::new_spanned(
                                        attribute,
                                        "Definition role must be a literal",
                                    )
                                    .to_compile_error();
                                }
                            }
                            _ => {
                                return syn::Error::new_spanned(
                                    attribute,
                                    "Unknown causal field policy",
                                )
                                .to_compile_error()
                            }
                        }
                    }
                    if runtime && role.is_some() {
                        return syn::Error::new_spanned(field, "Conflicting causal policies")
                            .to_compile_error();
                    }
                    if runtime {
                        return quote! { writer.tag(concat!("runtime:", #label)); };
                    }
                    let code = field_code(&field.ty, binding.clone(), role.as_ref());
                    return quote! { writer.tag(#label); #code };
                }
                let code = field_code(&field.ty, binding.clone(), None);
                quote! { writer.tag(#label); #code }
            })
            .collect::<Vec<_>>()
    };
    let body = match &input.data {
        Data::Struct(data) => {
            let bindings = data
                .fields
                .iter()
                .enumerate()
                .map(|(index, field)| match &field.ident {
                    Some(name) => quote! { &self.#name },
                    None => {
                        let index = syn::Index::from(index);
                        quote! { &self.#index }
                    }
                })
                .collect::<Vec<_>>();
            let fields = fields(&data.fields, &bindings);
            quote! { #(#fields)* }
        }
        Data::Enum(data) => {
            let variants = data.variants.iter().map(|variant| {
                let variant_name = &variant.ident;
                let label = variant_name.to_string();
                let names = (0..variant.fields.len())
                    .map(|index| format_ident!("field_{index}"))
                    .collect::<Vec<_>>();
                let bindings = names
                    .iter()
                    .map(|name| quote! { #name })
                    .collect::<Vec<_>>();
                let code = fields(&variant.fields, &bindings);
                let pattern = match &variant.fields {
                    Fields::Named(fields) => {
                        let fields = fields
                            .named
                            .iter()
                            .map(|field| field.ident.as_ref().unwrap());
                        quote! { { #(#fields: #names),* } }
                    }
                    Fields::Unnamed(_) => quote! { ( #(#names),* ) },
                    Fields::Unit => quote! {},
                };
                quote! { Self::#variant_name #pattern => { writer.tag(#label); #(#code)* } }
            });
            quote! { match self { #(#variants),* } }
        }
        Data::Union(_) => {
            return syn::Error::new_spanned(name, "Causal union fields require a manual mapping")
                .to_compile_error()
                .into()
        }
    };
    quote! {
        impl #implementation ::sts2_core::causal::CausalHash for #name #types #bounds {
            fn causal_feed(&self, writer: &mut ::sts2_core::causal::CausalWriter<'_>) -> Result<(), ::sts2_core::causal::CausalError> {
                writer.enter(concat!(module_path!(), "::", stringify!(#name)))?;
                writer.tag_derive_once(#derive_identity);
                #(#scope_enter)*
                #body
                #(#scope_leave)*
                writer.leave();
                Ok(())
            }
        }
    }.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callable_roles_encode_names_but_unclassified_types_cannot_sneak_through() {
        let role = syn::LitStr::new("effect", proc_macro2::Span::call_site());
        let direct: Type = syn::parse_quote!(fn(&mut State, Uid));
        let optional: Type = syn::parse_quote!(Option<fn(&mut State, Uid)>);
        for ty in [direct, optional] {
            let code = field_code(&ty, quote!(&self.effect), Some(&role)).to_string();
            assert!(code.contains("definition_named"));
            assert!(code.contains("effect"));
        }
        for ty in [syn::parse_quote!(u64), syn::parse_quote!(Option<u64>)] {
            assert!(field_code(&ty, quote!(&self.value), Some(&role))
                .to_string()
                .contains("compile_error"));
        }
        let unknown: Type = syn::parse_quote!(fn());
        assert!(field_code(&unknown, quote!(&self.effect), None)
            .to_string()
            .contains("writer . definition"));
    }
}
