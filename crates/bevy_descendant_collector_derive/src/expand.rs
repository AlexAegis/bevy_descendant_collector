use proc_macro2::TokenStream;
use quote::quote;
use syn::DeriveInput;

use crate::{
	parse::{FieldKind, parse_target_spec},
	prefix_trie::build_lookup_plan,
};

pub(crate) fn expand_entity_collector_target(input: DeriveInput) -> syn::Result<TokenStream> {
	let spec = parse_target_spec(input)?;
	let struct_name = &spec.struct_name;
	let root_name = &spec.root_name;
	let (impl_generics, ty_generics, where_clause) = spec.generics.split_for_impl();

	let private = quote!(::bevy_descendant_collector::__private);
	let plan = build_lookup_plan(&spec.fields);

	let needs_bundle_bound = !spec.generics.params.is_empty();
	let impl_where_clause = if needs_bundle_bound {
		let existing_predicates = where_clause
			.into_iter()
			.flat_map(|clause| clause.predicates.iter());
		quote! {
			where
				#(#existing_predicates,)*
				Self: #private::Bundle
		}
	} else {
		quote!(#where_clause)
	};

	let uses_root = spec
		.fields
		.iter()
		.any(|field| matches!(field.kind, FieldKind::Root | FieldKind::Path(_)));
	let uses_query = spec
		.fields
		.iter()
		.any(|field| matches!(field.kind, FieldKind::Path(_)));

	let root_param = if uses_root {
		quote!(entity_source_root)
	} else {
		quote!(_entity_source_root)
	};
	let query_param = if uses_query {
		quote!(named_query)
	} else {
		quote!(_named_query)
	};

	let mut assignments = Vec::with_capacity(spec.fields.len());
	for (field_index, field) in spec.fields.iter().enumerate() {
		let ident = &field.ident;
		let assignment = match &field.kind {
			FieldKind::Root => quote! {
				#ident: entity_source_root,
			},
			FieldKind::PhantomData => quote! {
				#ident: ::core::marker::PhantomData,
			},
			FieldKind::Path(segments) => {
				let Some(lookup_expr) = &plan.field_exprs[field_index] else {
					return Err(syn::Error::new_spanned(
						ident,
						"internal error: missing lookup expression for path field",
					));
				};
				let formatted_path = segments
					.iter()
					.map(|segment| format!("{segment:?}"))
					.collect::<Vec<_>>()
					.join(", ");
				let error_msg = format!(
					"Named descendant not found for {struct_name} at [{formatted_path}]. Available name paths:\n"
				);
				quote! {
					#ident: #lookup_expr.unwrap_or_else(|| {
						let named_entity_paths = #private::collect_named_entity_paths(
							entity_source_root,
							named_query,
						);
						::core::panic!("{}{:#?}", #error_msg, named_entity_paths);
					}),
				}
			}
		};
		assignments.push(assignment);
	}

	let bindings = &plan.bindings;

	Ok(quote! {
		impl #impl_generics #private::DescendantLoader for #struct_name #ty_generics #impl_where_clause {
			fn get_root_entity_name() -> &'static ::core::primitive::str {
				#root_name
			}

			fn collect_descendants(
				commands: &mut #private::Commands,
				#root_param: #private::Entity,
				entity_map_target: #private::Entity,
				#query_param: &#private::Query<(
					#private::Entity,
					::core::option::Option<&#private::Name>,
					::core::option::Option<&#private::Children>,
				)>,
			) {
				#(#bindings)*
				let collected = Self {
					#(#assignments)*
				};
				commands.entity(entity_map_target).insert(collected);
			}
		}
	})
}

#[cfg(test)]
mod tests {
	use quote::quote;
	use syn::DeriveInput;

	use super::expand_entity_collector_target;

	fn expand_tokens(tokens: proc_macro2::TokenStream) -> syn::Result<String> {
		let input: DeriveInput = syn::parse2(tokens)?;
		let expanded = expand_entity_collector_target(input)?;
		Ok(expanded.to_string())
	}

	#[test]
	fn deduplicates_shared_prefixes_and_binds_empty_path_directly() {
		let expanded = expand_tokens(quote! {
			#[name_path("Armature")]
			pub struct MyTurretArmature {
				#[name_path()]
				pub root: Entity,
				#[name_path("Bone.Root")]
				pub base: Entity,
				#[name_path("Bone.Root", "Bone.Neck")]
				pub neck: Entity,
				#[name_path("Bone.Root", "Bone.Neck", "Bone.Head")]
				pub head: Entity,
				#[name_path("Bone.Head.IK_CTRL")]
				pub head_ik_ctrl: Entity,
			}
		})
		.expect("valid turret derive input should expand");

		assert!(expanded.contains("root : entity_source_root"));
		assert!(expanded.contains(":: bevy_descendant_collector :: __private :: DescendantLoader"));
		assert!(expanded.contains(":: core :: option :: Option"));
		assert!(expanded.contains(":: core :: panic !"));
		assert!(!expanded.contains("Self : :: bevy_descendant_collector :: __private :: Bundle"));
		assert_eq!(expanded.matches("& [\"Bone.Root\"]").count(), 1);
		assert_eq!(expanded.matches("& [\"Bone.Neck\"]").count(), 1);
		assert_eq!(expanded.matches("& [\"Bone.Head\"]").count(), 1);
		assert_eq!(expanded.matches("& [\"Bone.Head.IK_CTRL\"]").count(), 1);
	}

	#[test]
	fn allows_omitted_struct_name_path_and_generic_phantom_data() {
		let expanded = expand_tokens(quote! {
			struct GenericTarget<'a, T, const N: usize>
			where
				T: Copy,
			{
				#[name_path("Child")]
				child: Entity,
				_marker: PhantomData<&'a T>,
			}
		})
		.expect("generic struct without struct name_path should expand");

		assert!(expanded.contains(
			"fn get_root_entity_name () -> & 'static :: core :: primitive :: str { \"\" }"
		));
		assert!(expanded.contains("_marker : :: core :: marker :: PhantomData"));
		assert!(expanded.contains(
			"where T : Copy , Self : :: bevy_descendant_collector :: __private :: Bundle"
		));

		let const_only = expand_tokens(quote! {
			struct ConstOnly<const N: usize> {
				#[name_path("Child")]
				child: Entity,
			}
		})
		.expect("const-generic struct should expand");
		assert!(
			const_only.contains("where Self : :: bevy_descendant_collector :: __private :: Bundle")
		);
	}

	#[test]
	fn rejects_non_string_tokens_in_struct_and_field_name_path() {
		let err = expand_tokens(quote! {
			#[name_path(123)]
			struct BadStructAttr {
				#[name_path("a")]
				a: Entity,
			}
		})
		.expect_err("non-string struct name_path must fail");
		assert!(err.to_string().contains("expected string literal"));

		let err = expand_tokens(quote! {
			struct BadFieldAttr {
				#[name_path(not_a_string)]
				a: Entity,
			}
		})
		.expect_err("non-string field name_path must fail");
		assert!(err.to_string().contains("expected string literal"));
	}

	#[test]
	fn rejects_multi_segment_and_empty_struct_name_path() {
		let err = expand_tokens(quote! {
			#[name_path("a", "b")]
			struct MultiRoot {
				#[name_path("c")]
				c: Entity,
			}
		})
		.expect_err("multi-segment struct name_path must fail");
		assert!(err.to_string().contains("single root entity name"));

		let err = expand_tokens(quote! {
			#[name_path()]
			struct EmptyRoot {
				#[name_path("c")]
				c: Entity,
			}
		})
		.expect_err("empty struct name_path must fail");
		assert!(err.to_string().contains("single string literal"));
	}

	#[test]
	fn rejects_duplicate_name_path_attributes() {
		let err = expand_tokens(quote! {
			#[name_path("a")]
			#[name_path("b")]
			struct DupStruct {
				#[name_path("c")]
				c: Entity,
			}
		})
		.expect_err("duplicate struct name_path must fail");
		assert!(err.to_string().contains("duplicate"));

		let err = expand_tokens(quote! {
			struct DupField {
				#[name_path("a")]
				#[name_path("b")]
				c: Entity,
			}
		})
		.expect_err("duplicate field name_path must fail");
		assert!(err.to_string().contains("duplicate"));
	}

	#[test]
	fn rejects_non_list_attributes_missing_field_attr_and_unsupported_items() {
		let err = expand_tokens(quote! {
			#[name_path = "a"]
			struct NameValueStruct {
				#[name_path("c")]
				c: Entity,
			}
		})
		.expect_err("name-value struct name_path must fail");
		assert!(err.to_string().contains("parenthesized"));

		let err = expand_tokens(quote! {
			#[name_path]
			struct BareStructAttr {
				#[name_path("c")]
				c: Entity,
			}
		})
		.expect_err("bare struct name_path must fail");
		assert!(err.to_string().contains("parenthesized"));

		let err = expand_tokens(quote! {
			struct NameValueField {
				#[name_path = "a"]
				c: Entity,
			}
		})
		.expect_err("name-value field name_path must fail");
		assert!(err.to_string().contains("parenthesized"));

		let err = expand_tokens(quote! {
			struct BareFieldAttr {
				#[name_path]
				c: Entity,
			}
		})
		.expect_err("bare field name_path must fail");
		assert!(err.to_string().contains("parenthesized"));

		let err = expand_tokens(quote! {
			struct MissingFieldAttr {
				a: Entity,
			}
		})
		.expect_err("field without name_path must fail");
		assert!(err.to_string().contains("must have a `#[name_path(...)]`"));

		let err = expand_tokens(quote! {
			enum NotAStruct {
				A,
			}
		})
		.expect_err("enum must fail");
		assert!(err.to_string().contains("structs with named fields"));

		let err = expand_tokens(quote! {
			union UnionNotSupported {
				a: u8,
			}
		})
		.expect_err("union must fail");
		assert!(err.to_string().contains("structs with named fields"));

		let err = expand_tokens(quote! {
			struct TupleStruct(Entity);
		})
		.expect_err("tuple struct must fail");
		assert!(err.to_string().contains("named fields"));

		let err = expand_tokens(quote! {
			struct UnitStruct;
		})
		.expect_err("unit struct must fail");
		assert!(err.to_string().contains("named fields"));
	}
}
