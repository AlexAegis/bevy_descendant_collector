use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::Ident;

use crate::parse::{FieldKind, ParsedField};

pub(crate) struct LookupPlan {
	pub(crate) bindings: Vec<TokenStream>,
	pub(crate) field_exprs: Vec<Option<TokenStream>>,
}

struct TrieNode {
	segment: String,
	field_indices: Vec<usize>,
	children: Vec<TrieNode>,
}

impl TrieNode {
	fn new(segment: String) -> Self {
		Self {
			segment,
			field_indices: Vec::new(),
			children: Vec::new(),
		}
	}

	fn child_mut(&mut self, segment: &str) -> &mut Self {
		if let Some(pos) = self
			.children
			.iter()
			.position(|child| child.segment == segment)
		{
			return &mut self.children[pos];
		}
		self.children.push(Self::new(segment.to_owned()));
		let last = self.children.len() - 1;
		&mut self.children[last]
	}
}

pub(crate) fn build_lookup_plan(fields: &[ParsedField]) -> LookupPlan {
	let mut root = TrieNode::new(String::new());

	for (field_index, field) in fields.iter().enumerate() {
		if let FieldKind::Path(segments) = &field.kind {
			let mut current = &mut root;
			for segment in segments {
				current = current.child_mut(segment);
			}
			current.field_indices.push(field_index);
		}
	}

	let mut bindings = Vec::new();
	let mut field_exprs = vec![None; fields.len()];
	let mut next_id = 0usize;

	for child in &root.children {
		emit_node(child, None, &mut next_id, &mut bindings, &mut field_exprs);
	}

	LookupPlan {
		bindings,
		field_exprs,
	}
}

fn emit_node(
	node: &TrieNode,
	parent_binding: Option<&Ident>,
	next_id: &mut usize,
	bindings: &mut Vec<TokenStream>,
	field_exprs: &mut [Option<TokenStream>],
) {
	let mut segments = vec![node.segment.as_str()];
	let mut current = node;
	while current.field_indices.is_empty() && current.children.len() == 1 {
		current = &current.children[0];
		segments.push(current.segment.as_str());
	}

	let private = quote!(::bevy_descendant_collector::__private);

	if current.children.is_empty() {
		let lookup_call = match parent_binding {
			None => quote! {
				#private::find_named_entity(entity_source_root, named_query, &[#(#segments),*])
			},
			Some(parent) => quote! {
				#parent.find_first_descendant(named_query, &[#(#segments),*])
			},
		};

		if current.field_indices.len() == 1 {
			let field_index = current.field_indices[0];
			field_exprs[field_index] = Some(lookup_call);
		} else if current.field_indices.len() > 1 {
			let binding = next_binding_ident(next_id);
			bindings.push(quote! {
				let #binding = #lookup_call;
			});
			for &field_index in &current.field_indices {
				field_exprs[field_index] = Some(quote!(#binding));
			}
		}
		return;
	}

	let binding = next_binding_ident(next_id);
	let lookup_stmt = match parent_binding {
		None => quote! {
			let #binding = #private::MatchedEntities::find_descendants_of(
				entity_source_root,
				named_query,
				&[#(#segments),*],
			);
		},
		Some(parent) => quote! {
			let #binding = #parent.find_descendants(named_query, &[#(#segments),*]);
		},
	};
	bindings.push(lookup_stmt);

	for &field_index in &current.field_indices {
		field_exprs[field_index] = Some(quote!(#binding.first()));
	}

	for child in &current.children {
		emit_node(child, Some(&binding), next_id, bindings, field_exprs);
	}
}

fn next_binding_ident(next_id: &mut usize) -> Ident {
	let ident = Ident::new(&format!("__bevy_dc_path_{}", *next_id), Span::call_site());
	*next_id += 1;
	ident
}
