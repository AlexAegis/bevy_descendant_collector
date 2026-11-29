#[cfg(test)]
extern crate self as bevy_descendant_collector;

mod helpers;
mod matched_entities;
mod plugin;

#[doc(hidden)]
pub mod __private {
	pub use bevy_ecs::{
		bundle::Bundle,
		entity::Entity,
		hierarchy::Children,
		name::Name,
		system::{Commands, Query},
	};

	pub use crate::{
		DescendantLoader, collect_named_entity_paths, find_named_entity,
		matched_entities::MatchedEntities,
	};
}

pub use bevy_descendant_collector_derive::EntityCollectorTarget;
pub use helpers::*;
pub use plugin::*;
