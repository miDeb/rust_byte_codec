use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{
    parse_macro_input, punctuated::Punctuated, token::Comma, Data, DeriveInput, Fields, Variant,
};

#[proc_macro_derive(ByteCodec)]
pub fn derive_byte_codec(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let type_name = &input.ident;

    let expanded = match &input.data {
        Data::Enum(data_enum) => {
            let variants = &data_enum.variants;
            let discriminant_impl = build_discriminant(type_name, variants);
            let serialize_impl = build_serialize(type_name, variants);
            let deserialize_impl = build_deserialize(type_name, variants);

            quote! {
                impl ByteCodec for #type_name {
                    #discriminant_impl
                    #serialize_impl
                    #deserialize_impl
                }
            }
        }
        Data::Struct(data_struct) => {
            let serialize_impl = build_struct_serialize(type_name, &data_struct.fields);
            let deserialize_impl = build_struct_deserialize(type_name, &data_struct.fields);

            quote! {
                impl ByteCodec for #type_name {
                    #serialize_impl
                    #deserialize_impl
                }
            }
        }
        Data::Union(_) => panic!("ByteCodec cannot be derived for unions"),
    };

    TokenStream::from(expanded)
}

fn build_discriminant(
    enum_name: &syn::Ident,
    variants: &Punctuated<Variant, Comma>,
) -> proc_macro2::TokenStream {
    let match_arms = variants.iter().map(|variant| {
        let variant_name = &variant.ident;
        let (_, discriminant) = variant.discriminant.as_ref().expect("Must explicitly specify discriminant");
        match &variant.fields {
            Fields::Named(_) => {
                quote! {
                    #enum_name::#variant_name { .. } => #discriminant,
                }
            }
            Fields::Unnamed(_) => {
                quote! {
                    #enum_name::#variant_name(..) => #discriminant,
                }
            }
            Fields::Unit => {
                quote! {
                    #enum_name::#variant_name => #discriminant,
                }
            }
        }
    });

    let expanded = quote! {
        fn discriminant(&self) -> u8 {
            match self {
                #(#match_arms)*
            }
        }
    };

    return expanded;
}

fn build_serialize(
    enum_name: &syn::Ident,
    variants: &Punctuated<Variant, Comma>,
) -> proc_macro2::TokenStream {
    let match_arms = variants.iter().map(|variant| {
        let variant_name = &variant.ident;

        match &variant.fields {
            Fields::Named(fields) => {
                let field_names: Vec<_> = fields.named.iter().map(|f| &f.ident).collect();

                quote! {
                    #enum_name::#variant_name { #(ref #field_names),* } => {
                        // Call .serialize() on every field and combine
                        #( #field_names.serialize(out); )*
                    }
                }
            }
            Fields::Unnamed(fields) => {
                // Generate dummy identifiers for the tuple fields (e.g., f0, f1, f2)
                let field_idents: Vec<_> = (0..fields.unnamed.len())
                    .map(|i| format_ident!("f{}", i))
                    .collect();

                quote! {
                    #enum_name::#variant_name( #(ref #field_idents),* ) => {
                        #( #field_idents.serialize(out); )*
                    }
                }
            }
            Fields::Unit => {
                quote! {
                    #enum_name::#variant_name => {}
                }
            }
        }
    });

    let expanded = quote! { fn serialize(&self, out: &mut Vec<u8>) {
        let discriminant = self.discriminant();
        out.push(discriminant);
        match self {
            #(#match_arms)*
        }
    }};

    return expanded;
}

fn build_deserialize(
    enum_name: &syn::Ident,
    variants: &Punctuated<Variant, Comma>,
) -> proc_macro2::TokenStream {
    let match_arms = variants.iter().map(|variant| {
        let variant_name = &variant.ident;
        let (_, variant_discriminant) = variant.discriminant.as_ref().expect("Must explicitly specify discriminant");

        match &variant.fields {
            Fields::Named(fields) => {
                let field_names: Vec<_> = fields.named.iter().map(|f| &f.ident).collect();

                quote! {
                    #variant_discriminant => {
                        #(
                            let (#field_names, input) = ByteCodec::deserialize(input)?;
                        )*
                        Ok((#enum_name::#variant_name { #( #field_names ),* }, input))
                    }
                }
            }
            Fields::Unnamed(fields) => {
                let field_idents: Vec<_> = (0..fields.unnamed.len())
                    .map(|i| format_ident!("f{}", i))
                    .collect();

                quote! {
                    #variant_discriminant => {
                        #(
                            let (#field_idents, input) = ByteCodec::deserialize(input)?;
                        )*
                        Ok((#enum_name::#variant_name( #( #field_idents ),* ), input))
                    }
                }
            }
            Fields::Unit => {
                quote! {
                    #variant_discriminant => Ok((#enum_name::#variant_name, input))
                }
            }
        }
    });

    let expanded = quote! { fn deserialize(input: &[u8]) -> Result<(Self, &[u8]), DeserializationError> {
        let (discriminant, input) = input
            .split_first()
            .ok_or(DeserializationError::NotEnoughData)?;

        match discriminant {
            #(#match_arms,)*
            _ => Err(DeserializationError::InvalidDiscriminant(*discriminant)),
        }
    }};

    return expanded;
}

fn build_struct_serialize(
    type_name: &syn::Ident,
    fields: &Fields,
) -> proc_macro2::TokenStream {
    match fields {
        Fields::Named(fields) => {
            let field_names: Vec<_> = fields.named.iter().map(|f| &f.ident).collect();
            quote! {
                fn serialize(&self, out: &mut Vec<u8>) {
                    let #type_name { #( ref #field_names ),* } = self;
                    #( #field_names.serialize(out); )*
                }
            }
        }
        Fields::Unnamed(fields) => {
            let field_idents: Vec<_> = (0..fields.unnamed.len())
                .map(|i| format_ident!("f{}", i))
                .collect();

            quote! {
                fn serialize(&self, out: &mut Vec<u8>) {
                    let #type_name( #( ref #field_idents ),* ) = self;
                    #( #field_idents.serialize(out); )*
                }
            }
        }
        Fields::Unit => {
            quote! {
                fn serialize(&self, _out: &mut Vec<u8>) {
                }
            }
        }
    }
}

fn build_struct_deserialize(
    type_name: &syn::Ident,
    fields: &Fields,
) -> proc_macro2::TokenStream {
    match fields {
        Fields::Named(fields) => {
            let field_names: Vec<_> = fields.named.iter().map(|f| &f.ident).collect();

            quote! {
                fn deserialize(input: &[u8]) -> Result<(Self, &[u8]), DeserializationError> {
                    #(
                        let (#field_names, input) = ByteCodec::deserialize(input)?;
                    )*
                    Ok((#type_name { #( #field_names ),* }, input))
                }
            }
        }
        Fields::Unnamed(fields) => {
            let field_idents: Vec<_> = (0..fields.unnamed.len())
                .map(|i| format_ident!("f{}", i))
                .collect();

            quote! {
                fn deserialize(input: &[u8]) -> Result<(Self, &[u8]), DeserializationError> {
                    #(
                        let (#field_idents, input) = ByteCodec::deserialize(input)?;
                    )*
                    Ok((#type_name( #( #field_idents ),* ), input))
                }
            }
        }
        Fields::Unit => {
            quote! {
                fn deserialize(input: &[u8]) -> Result<(Self, &[u8]), DeserializationError> {
                    Ok((#type_name, input))
                }
            }
        }
    }
}