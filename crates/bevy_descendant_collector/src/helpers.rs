use bevy_ecs::{entity::Entity, hierarchy::Children, name::Name, system::Query};

const UNNAMED_ENTITY_SEGMENT: &str = "<unnamed>";

pub fn find_named_entity(
	root_entity: Entity,
	named_query: &Query<(Entity, Option<&Name>, Option<&Children>)>,
	search_terms: &[&str],
) -> Option<Entity> {
	let Some((&target, rest)) = search_terms.split_first() else {
		return named_query.contains(root_entity).then_some(root_entity);
	};

	let children = named_query.get(root_entity).ok()?.2?;

	children
		.iter()
		.filter_map(|child_entity| named_query.get(*child_entity).ok())
		.filter(|(_, name_opt, _)| name_opt.is_some_and(|name| name.as_str() == target))
		.find_map(|(entity, _, _)| {
			if rest.is_empty() {
				Some(entity)
			} else {
				find_named_entity(entity, named_query, rest)
			}
		})
}

pub fn find_named_grandchild(
	root_entity: Entity,
	named_query: &Query<(Entity, Option<&Name>, Option<&Children>)>,
	target_name: &str,
) -> Option<Entity> {
	named_query
		.get(root_entity)
		.iter()
		.flat_map(|(_e, _name, immediate_children)| immediate_children)
		.flat_map(|children| children.iter())
		.flat_map(|child| named_query.get(*child))
		.flat_map(|(_e, _child_name, grand_children)| grand_children)
		.flat_map(|grand_children| grand_children.iter())
		.flat_map(|grand_child| named_query.get(*grand_child))
		.find(|(_e, grand_child_name, _ggch)| {
			grand_child_name.is_some_and(|name| target_name == name.as_str())
		})
		.map(|(entity, _grand_child_name, _ggch)| entity)
}

/// Collects named descendant paths relative to `source_root`.
///
/// Unnamed intermediate entities that lead to named descendants appear as
/// `"<unnamed>"`. Named entities whose children produce no named descendant
/// paths are recorded as leaf paths.
pub fn collect_named_entity_paths(
	source_root: Entity,
	named_query: &Query<(Entity, Option<&Name>, Option<&Children>)>,
) -> Vec<Vec<String>> {
	let mut paths = Vec::new();
	let Ok((_, _, Some(children))) = named_query.get(source_root) else {
		return paths;
	};

	let mut current_path = Vec::new();
	for child in children.iter() {
		collect_paths_internal(*child, &mut current_path, named_query, &mut paths);
	}
	paths
}

fn collect_paths_internal<'a>(
	entity: Entity,
	current_path: &mut Vec<&'a str>,
	named_query: &'a Query<(Entity, Option<&Name>, Option<&Children>)>,
	paths: &mut Vec<Vec<String>>,
) -> bool {
	let Ok((_, name_opt, children_opt)) = named_query.get(entity) else {
		return false;
	};

	let is_named = name_opt.is_some();
	let segment = name_opt.map_or(UNNAMED_ENTITY_SEGMENT, Name::as_str);
	current_path.push(segment);

	let mut emitted_descendant = false;
	if let Some(children) = children_opt {
		for child in children.iter() {
			if collect_paths_internal(*child, current_path, named_query, paths) {
				emitted_descendant = true;
			}
		}
	}

	if !emitted_descendant && is_named {
		paths.push(
			current_path
				.iter()
				.map(|segment| (*segment).to_owned())
				.collect(),
		);
		emitted_descendant = true;
	}

	current_path.pop();
	emitted_descendant
}

#[cfg(test)]
mod test {
	use bevy::prelude::*;

	use crate::helpers::{collect_named_entity_paths, find_named_entity, find_named_grandchild};

	#[derive(Resource, Default)]
	struct EntitySubject {
		root: Option<Entity>,
		foo2_bar_baz2: Option<Entity>,
	}

	fn setup_entities(mut commands: Commands, mut entity_subject: ResMut<EntitySubject>) {
		let mut foo2_bar_baz2 = None;
		let root = commands
			.spawn(())
			.with_children(|root_entity| {
				root_entity
					.spawn(Name::new("foo1"))
					.with_children(|foo_entity| {
						foo_entity
							.spawn(Name::new("bar"))
							.with_children(|bar_entity| {
								bar_entity.spawn(Name::new("baz"));
								bar_entity.spawn(Name::new("baz2"));
								bar_entity.spawn(());
							});
					});

				root_entity
					.spawn(Name::new("foo2"))
					.with_children(|foo_entity| {
						foo_entity
							.spawn(Name::new("bar"))
							.with_children(|bar_entity| {
								bar_entity.spawn(Name::new("baz"));
								foo2_bar_baz2 = Some(bar_entity.spawn(Name::new("baz2")).id());
								bar_entity.spawn(Name::new("baz3"));
							});
					});
			})
			.id();

		entity_subject.root = Some(root);
		entity_subject.foo2_bar_baz2 = foo2_bar_baz2;
	}

	fn assert_find_baz2(
		entity_subject: Res<EntitySubject>,
		named_query: Query<(Entity, Option<&Name>, Option<&Children>)>,
	) {
		let root_entity = entity_subject.root.expect("root should be defined");
		let expected_baz2 = entity_subject
			.foo2_bar_baz2
			.expect("baz2 should be defined");

		let my_baz2 = find_named_entity(root_entity, &named_query, &["foo2", "bar", "baz2"]);
		assert_eq!(my_baz2, Some(expected_baz2));

		let (_entity, name, _children) = named_query
			.get(my_baz2.expect("baz2 should be found"))
			.expect("baz2 entity should exist");
		assert_eq!(name.expect("baz2 should have a name").as_str(), "baz2");

		assert_eq!(
			find_named_entity(root_entity, &named_query, &[]),
			Some(root_entity)
		);
		assert_eq!(
			find_named_entity(Entity::PLACEHOLDER, &named_query, &[]),
			None
		);
		assert_eq!(
			find_named_entity(root_entity, &named_query, &["foo2", "missing"]),
			None
		);
	}

	#[test]
	fn find_named_entity_resolves_target_and_validates_empty_path() {
		let mut app = App::new();
		app.init_resource::<EntitySubject>();
		app.add_systems(Startup, setup_entities);
		app.add_systems(Update, assert_find_baz2);
		app.update();
		app.update();
	}

	#[test]
	fn find_named_entity_backtracks_across_duplicate_siblings() {
		let mut world = World::new();
		let mut target_deep = None;
		let mut target_mid = None;

		let root = world
			.spawn(Name::new("Root"))
			.with_children(|root| {
				root.spawn(Name::new("Branch")).with_children(|branch| {
					branch.spawn(Name::new("Sub")).with_children(|sub| {
						sub.spawn(Name::new("Other"));
					});
				});
				root.spawn(Name::new("Branch")).with_children(|branch| {
					branch.spawn(Name::new("Sub")).with_children(|sub| {
						target_deep = Some(sub.spawn(Name::new("Target")).id());
					});
					target_mid = Some(branch.spawn(Name::new("Unique")).id());
				});
			})
			.id();

		let mut query_state = world.query::<(Entity, Option<&Name>, Option<&Children>)>();
		let query = query_state.query(&world);

		assert_eq!(
			find_named_entity(root, &query, &["Branch", "Sub", "Target"]),
			target_deep
		);
		assert_eq!(
			find_named_entity(root, &query, &["Branch", "Unique"]),
			target_mid
		);
		assert_eq!(
			find_named_entity(root, &query, &["Branch", "Sub", "Missing"]),
			None
		);
	}

	#[test]
	fn find_named_grandchild_traverses_unnamed_and_multiple_children() {
		let mut world = World::new();
		let mut armature = None;
		let mut nested_child = None;

		let root = world
			.spawn(Name::new("Turret"))
			.with_children(|root| {
				root.spawn(Name::new("DirectMatch"));
				root.spawn(()).with_children(|scene_wrapper| {
					scene_wrapper.spawn(Name::new("Other"));
				});
				root.spawn(()).with_children(|scene_wrapper| {
					armature = Some(
						scene_wrapper
							.spawn(Name::new("Armature"))
							.with_children(|arm| {
								nested_child = Some(arm.spawn(Name::new("TooDeep")).id());
							})
							.id(),
					);
				});
			})
			.id();

		let mut query_state = world.query::<(Entity, Option<&Name>, Option<&Children>)>();
		let query = query_state.query(&world);

		assert_eq!(find_named_grandchild(root, &query, "Armature"), armature);
		assert_eq!(find_named_grandchild(root, &query, "DirectMatch"), None);
		assert_eq!(find_named_grandchild(root, &query, "TooDeep"), None);
		assert!(nested_child.is_some());
		assert_eq!(
			find_named_grandchild(Entity::PLACEHOLDER, &query, "Armature"),
			None
		);
	}

	fn assert_collect_named_descendants(
		entity_subject: Res<EntitySubject>,
		named_query: Query<(Entity, Option<&Name>, Option<&Children>)>,
	) {
		let root_entity = entity_subject.root.expect("root should be defined");

		let named_entity_paths = collect_named_entity_paths(root_entity, &named_query);

		assert_eq!(
			named_entity_paths,
			vec![
				vec!["foo1", "bar", "baz"],
				vec!["foo1", "bar", "baz2"],
				vec!["foo2", "bar", "baz"],
				vec!["foo2", "bar", "baz2"],
				vec!["foo2", "bar", "baz3"]
			]
		);
	}

	#[test]
	fn collect_named_entity_paths_lists_relative_descendant_paths() {
		let mut app = App::new();
		app.init_resource::<EntitySubject>();
		app.add_systems(Startup, setup_entities);
		app.add_systems(Update, assert_collect_named_descendants);
		app.update();
		app.update();
	}

	#[test]
	fn collect_named_entity_paths_handles_named_root_unnamed_wrappers_and_unnamed_children() {
		let mut world = World::new();
		let mut armature = None;
		let mut empty_named_root = None;

		let scene_root = world
			.spawn(Name::new("Turret"))
			.with_children(|root| {
				root.spawn(()).with_children(|scene_wrapper| {
					armature = Some(
						scene_wrapper
							.spawn(Name::new("Armature"))
							.with_children(|arm| {
								arm.spawn(Name::new("Bone.Root")).with_children(|bone| {
									bone.spawn(());
									bone.spawn(()).with_children(|nested_unnamed| {
										nested_unnamed.spawn(());
									});
								});
								arm.spawn(Name::new("Bone.Tip"));
							})
							.id(),
					);
				});
				root.spawn(()).with_children(|unnamed_branch| {
					unnamed_branch.spawn(());
				});
				empty_named_root = Some(root.spawn(Name::new("EmptyRoot")).id());
			})
			.id();

		let mut query_state = world.query::<(Entity, Option<&Name>, Option<&Children>)>();
		let query = query_state.query(&world);

		assert_eq!(
			collect_named_entity_paths(scene_root, &query),
			vec![
				vec!["<unnamed>", "Armature", "Bone.Root"],
				vec!["<unnamed>", "Armature", "Bone.Tip"],
				vec!["EmptyRoot"],
			]
		);

		let armature_entity = armature.expect("armature should be spawned");
		assert_eq!(
			collect_named_entity_paths(armature_entity, &query),
			vec![vec!["Bone.Root"], vec!["Bone.Tip"]]
		);

		let empty_entity = empty_named_root.expect("empty root should be spawned");
		assert!(collect_named_entity_paths(empty_entity, &query).is_empty());
		assert!(collect_named_entity_paths(Entity::PLACEHOLDER, &query).is_empty());
	}
}
