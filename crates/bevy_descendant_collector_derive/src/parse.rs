use syn::{
	Attribute, Data, DeriveInput, Fields, Generics, Ident, LitStr, Meta, Token, Type,
	punctuated::Punctuated,
};

pub(crate) enum FieldKind {
	Root,
	Path(Vec<String>),
	PhantomData,
}

pub(crate) struct ParsedField {
	pub(crate) ident: Ident,
	pub(crate) kind: FieldKind,
}

pub(crate) struct TargetSpec {
	pub(crate) struct_name: Ident,
	pub(crate) generics: Generics,
	pub(crate) root_name: String,
	pub(crate) fields: Vec<ParsedField>,
}

pub(crate) fn parse_target_spec(input: DeriveInput) -> syn::Result<TargetSpec> {
	let struct_name = input.ident;
	let generics = input.generics;
	let root_name = parse_struct_root_name(&input.attrs)?;

	let named_fields = match input.data {
		Data::Struct(data) => match data.fields {
			Fields::Named(fields) => fields.named,
			Fields::Unnamed(fields) => {
				return Err(syn::Error::new_spanned(
					fields,
					"EntityCollectorTarget only supports structs with named fields",
				));
			}
			Fields::Unit => {
				return Err(syn::Error::new_spanned(
					&struct_name,
					"EntityCollectorTarget only supports structs with named fields",
				));
			}
		},
		Data::Enum(data) => {
			return Err(syn::Error::new_spanned(
				data.enum_token,
				"EntityCollectorTarget can only be derived for structs with named fields",
			));
		}
		Data::Union(data) => {
			return Err(syn::Error::new_spanned(
				data.union_token,
				"EntityCollectorTarget can only be derived for structs with named fields",
			));
		}
	};

	let mut fields = Vec::with_capacity(named_fields.len());
	for field in named_fields {
		let Some(ident) = field.ident else {
			return Err(syn::Error::new_spanned(
				field,
				"EntityCollectorTarget requires named fields",
			));
		};

		let kind = match find_single_name_path_attr(&field.attrs)? {
			Some(attr) => {
				let segments = parse_field_path(attr)?;
				if segments.is_empty() {
					FieldKind::Root
				} else {
					FieldKind::Path(segments)
				}
			}
			None if is_phantom_data_type(&field.ty) => FieldKind::PhantomData,
			None => {
				return Err(syn::Error::new_spanned(
					&ident,
					format!(
						"field `{ident}` must have a `#[name_path(...)]` attribute (only `PhantomData` fields may omit it)"
					),
				));
			}
		};

		fields.push(ParsedField { ident, kind });
	}

	Ok(TargetSpec {
		struct_name,
		generics,
		root_name,
		fields,
	})
}

fn find_single_name_path_attr(attrs: &[Attribute]) -> syn::Result<Option<&Attribute>> {
	let mut found = None;
	for attr in attrs {
		if !attr.path().is_ident("name_path") {
			continue;
		}
		if found.is_some() {
			return Err(syn::Error::new_spanned(
				attr,
				"duplicate `#[name_path]` attribute",
			));
		}
		found = Some(attr);
	}
	Ok(found)
}

fn parse_struct_root_name(attrs: &[Attribute]) -> syn::Result<String> {
	let Some(attr) = find_single_name_path_attr(attrs)? else {
		return Ok(String::new());
	};

	let Meta::List(list) = &attr.meta else {
		return Err(syn::Error::new_spanned(
			attr,
			"struct-level `#[name_path(...)]` must use parenthesized string literal syntax",
		));
	};

	if list.tokens.is_empty() {
		return Err(syn::Error::new_spanned(
			attr,
			"struct-level `#[name_path(...)]` requires a single string literal; omit the attribute when no root name lookup is needed",
		));
	}

	let segments = attr.parse_args_with(Punctuated::<LitStr, Token![,]>::parse_terminated)?;
	let mut iter = segments.into_iter();
	let Some(first) = iter.next() else {
		return Err(syn::Error::new_spanned(
			attr,
			"struct-level `#[name_path(...)]` requires a single string literal",
		));
	};
	if let Some(extra) = iter.next() {
		return Err(syn::Error::new_spanned(
			extra,
			"struct-level `#[name_path(...)]` accepts only a single root entity name string literal",
		));
	}
	Ok(first.value())
}

fn parse_field_path(attr: &Attribute) -> syn::Result<Vec<String>> {
	let Meta::List(list) = &attr.meta else {
		return Err(syn::Error::new_spanned(
			attr,
			"field `#[name_path(...)]` must use parenthesized string literals",
		));
	};

	if list.tokens.is_empty() {
		return Ok(Vec::new());
	}

	let segments = attr.parse_args_with(Punctuated::<LitStr, Token![,]>::parse_terminated)?;
	Ok(segments.into_iter().map(|lit| lit.value()).collect())
}

fn is_phantom_data_type(ty: &Type) -> bool {
	match ty {
		Type::Path(type_path) => {
			type_path.qself.is_none()
				&& type_path
					.path
					.segments
					.last()
					.is_some_and(|segment| segment.ident == "PhantomData")
		}
		Type::Group(group) => is_phantom_data_type(&group.elem),
		_ => false,
	}
}
