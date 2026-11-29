mod expand;
mod parse;
mod prefix_trie;

use syn::{DeriveInput, parse_macro_input};

/// Derives `DescendantLoader` for a component struct whose fields map to named
/// descendants in a Bevy entity hierarchy.
#[proc_macro_derive(EntityCollectorTarget, attributes(name_path))]
pub fn entity_collector_target(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
	let derive_input = parse_macro_input!(input as DeriveInput);
	expand::expand_entity_collector_target(derive_input)
		.unwrap_or_else(syn::Error::into_compile_error)
		.into()
}
