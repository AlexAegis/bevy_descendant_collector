use bevy_ecs::{entity::Entity, hierarchy::Children, name::Name, system::Query};

use crate::find_named_entity;

#[derive(Debug)]
pub enum MatchedEntities {
	None,
	One(Entity),
	Many(Vec<Entity>),
}

impl MatchedEntities {
	fn push(&mut self, entity: Entity) {
		match self {
			Self::None => *self = Self::One(entity),
			Self::One(first) => *self = Self::Many(vec![*first, entity]),
			Self::Many(entities) => entities.push(entity),
		}
	}

	fn find_children_of_single(
		parent: Entity,
		named_query: &Query<(Entity, Option<&Name>, Option<&Children>)>,
		target_name: &str,
		out: &mut Self,
	) {
		let Ok((_, _, Some(children))) = named_query.get(parent) else {
			return;
		};

		for child in children.iter() {
			if let Ok((entity, Some(name), _)) = named_query.get(*child)
				&& name.as_str() == target_name
			{
				out.push(entity);
			}
		}
	}

	pub fn find_descendants_of(
		root_entity: Entity,
		named_query: &Query<(Entity, Option<&Name>, Option<&Children>)>,
		search_terms: &[&str],
	) -> Self {
		let Some((&first, rest)) = search_terms.split_first() else {
			return if named_query.contains(root_entity) {
				Self::One(root_entity)
			} else {
				Self::None
			};
		};

		let mut current = Self::None;
		Self::find_children_of_single(root_entity, named_query, first, &mut current);
		for &term in rest {
			if matches!(current, Self::None) {
				break;
			}
			current = current.find_children(named_query, term);
		}
		current
	}

	fn find_children(
		&self,
		named_query: &Query<(Entity, Option<&Name>, Option<&Children>)>,
		target_name: &str,
	) -> Self {
		let mut next = Self::None;
		match self {
			Self::None => {}
			Self::One(entity) => {
				Self::find_children_of_single(*entity, named_query, target_name, &mut next);
			}
			Self::Many(entities) => {
				for &entity in entities {
					Self::find_children_of_single(entity, named_query, target_name, &mut next);
				}
			}
		}
		next
	}

	pub fn find_descendants(
		&self,
		named_query: &Query<(Entity, Option<&Name>, Option<&Children>)>,
		search_terms: &[&str],
	) -> Self {
		let Some((&first, rest)) = search_terms.split_first() else {
			return match self {
				Self::None => Self::None,
				Self::One(entity) => Self::One(*entity),
				Self::Many(entities) => Self::Many(entities.clone()),
			};
		};

		let mut current = self.find_children(named_query, first);
		for &term in rest {
			if matches!(current, Self::None) {
				break;
			}
			current = current.find_children(named_query, term);
		}
		current
	}

	pub fn find_first_descendant(
		&self,
		named_query: &Query<(Entity, Option<&Name>, Option<&Children>)>,
		search_terms: &[&str],
	) -> Option<Entity> {
		match self {
			Self::None => None,
			Self::One(entity) => find_named_entity(*entity, named_query, search_terms),
			Self::Many(entities) => entities
				.iter()
				.find_map(|&entity| find_named_entity(entity, named_query, search_terms)),
		}
	}

	pub fn first(&self) -> Option<Entity> {
		match self {
			Self::None => None,
			Self::One(entity) => Some(*entity),
			Self::Many(entities) => entities.first().copied(),
		}
	}
}

#[cfg(test)]
mod test {
	use bevy_ecs::{entity::Entity, hierarchy::Children, name::Name, world::World};

	use super::MatchedEntities;

	#[test]
	fn handles_three_plus_duplicate_siblings_multi_segment_and_early_none() {
		let mut world = World::new();
		let mut b1 = None;
		let mut target_x = None;
		let mut target_y = None;

		let root = world
			.spawn(Name::new("Root"))
			.with_children(|root| {
				root.spawn(Name::new("A")).with_children(|a1| {
					b1 = Some(a1.spawn(Name::new("B")).id());
				});
				root.spawn(Name::new("A")).with_children(|a2| {
					a2.spawn(Name::new("B")).with_children(|b2| {
						b2.spawn(Name::new("C"));
						b2.spawn(Name::new("C")).with_children(|c2| {
							c2.spawn(Name::new("D")).with_children(|d| {
								target_x = Some(d.spawn(Name::new("X")).id());
							});
						});
						b2.spawn(Name::new("C")).with_children(|c3| {
							c3.spawn(Name::new("D"));
						});
					});
				});
				root.spawn(Name::new("A")).with_children(|a3| {
					a3.spawn(Name::new("B")).with_children(|b3| {
						b3.spawn(Name::new("C")).with_children(|c| {
							c.spawn(Name::new("D")).with_children(|d| {
								target_y = Some(d.spawn(Name::new("Y")).id());
							});
						});
					});
				});
			})
			.id();

		let mut query_state = world.query::<(Entity, Option<&Name>, Option<&Children>)>();
		let query = query_state.query(&world);

		let ab = MatchedEntities::find_descendants_of(root, &query, &["A", "B"]);
		assert_eq!(ab.first(), b1);
		assert!(matches!(ab, MatchedEntities::Many(ref list) if list.len() == 3));

		let cd = ab.find_descendants(&query, &["C", "D"]);
		assert!(matches!(cd, MatchedEntities::Many(ref list) if list.len() == 3));
		assert_eq!(cd.find_first_descendant(&query, &["X"]), target_x);
		assert_eq!(cd.find_first_descendant(&query, &["Y"]), target_y);

		let miss_root = MatchedEntities::find_descendants_of(root, &query, &["Missing", "B"]);
		assert!(matches!(miss_root, MatchedEntities::None));
		assert_eq!(miss_root.first(), None);
		assert_eq!(miss_root.find_first_descendant(&query, &["X"]), None);

		let miss_mid = ab.find_descendants(&query, &["Missing", "D"]);
		assert!(matches!(miss_mid, MatchedEntities::None));

		let empty_root = MatchedEntities::find_descendants_of(root, &query, &[]);
		assert_eq!(empty_root.first(), Some(root));
		let empty_placeholder =
			MatchedEntities::find_descendants_of(Entity::PLACEHOLDER, &query, &[]);
		assert_eq!(empty_placeholder.first(), None);
		assert_eq!(ab.find_descendants(&query, &[]).first(), b1);
	}
}
