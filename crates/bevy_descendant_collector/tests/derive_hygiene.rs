mod no_prelude_hygiene {
	#[expect(dead_code, reason = "verifies derive macro ignores shadowed names")]
	struct Bundle;
	#[expect(dead_code, reason = "verifies derive macro ignores shadowed names")]
	struct Commands;
	#[expect(dead_code, reason = "verifies derive macro ignores shadowed names")]
	struct DescendantLoader;
	#[expect(dead_code, reason = "verifies derive macro ignores shadowed names")]
	struct Entity;
	#[expect(dead_code, reason = "verifies derive macro ignores shadowed names")]
	struct MatchedEntities;
	#[expect(dead_code, reason = "verifies derive macro ignores shadowed names")]
	struct PhantomData;
	#[expect(dead_code, reason = "verifies derive macro ignores shadowed names")]
	struct Query;
	#[expect(dead_code, reason = "verifies derive macro ignores shadowed names")]
	struct Name;
	#[expect(dead_code, reason = "verifies derive macro ignores shadowed names")]
	struct Children;
	#[expect(dead_code, reason = "verifies derive macro ignores shadowed names")]
	#[expect(
		non_camel_case_types,
		reason = "shadows primitive str to verify derive macro hygiene"
	)]
	struct str;
	#[expect(dead_code, reason = "verifies derive macro ignores shadowed names")]
	enum Option {
		None,
	}
	#[expect(
		unused_macros,
		reason = "verifies derive macro ignores shadowed panic macro"
	)]
	macro_rules! panic {
		($($tt:tt)*) => {
			compile_error!("derive macro resolved shadowed panic!")
		};
	}

	#[derive(bevy_ecs::component::Component, bevy_descendant_collector::EntityCollectorTarget)]
	#[name_path("RootChild")]
	pub(super) struct HygieneTarget {
		#[name_path()]
		pub(super) root: bevy_ecs::entity::Entity,
		#[name_path("Branch", "Leaf")]
		pub(super) leaf: bevy_ecs::entity::Entity,
		#[name_path("Branch", "Sibling")]
		pub(super) sibling: bevy_ecs::entity::Entity,
	}

	#[derive(bevy_ecs::component::Component, bevy_descendant_collector::EntityCollectorTarget)]
	pub(super) struct DirectGenericTarget<T: Send + Sync + 'static> {
		#[name_path()]
		pub(super) root: bevy_ecs::entity::Entity,
		#[name_path("Sub", "Node")]
		pub(super) node: bevy_ecs::entity::Entity,
		pub(super) marker: core::marker::PhantomData<T>,
	}

	#[derive(bevy_ecs::component::Component, bevy_descendant_collector::EntityCollectorTarget)]
	pub(super) struct RootOnlyTarget<T: Send + Sync + 'static> {
		#[name_path()]
		pub(super) root: bevy_ecs::entity::Entity,
		pub(super) marker: core::marker::PhantomData<T>,
	}
}

use core::marker::PhantomData;

use bevy_app::{App, Startup};
use bevy_descendant_collector::{
	DescendantCollectorPlugin, DescendantCollectorTarget, EntityCollectorTarget,
	HierarchyRootPosition,
};
use bevy_ecs::{
	component::Component,
	entity::Entity,
	name::Name,
	resource::Resource,
	system::{Commands, ResMut},
};

use no_prelude_hygiene::{DirectGenericTarget, HygieneTarget, RootOnlyTarget};

#[derive(Resource, Default)]
struct RecordedEntities {
	target: Option<Entity>,
	root: Option<Entity>,
	base: Option<Entity>,
	first: Option<Entity>,
	second: Option<Entity>,
}

struct TagA;

#[test]
fn derive_compiles_and_collects_without_bevy_prelude() {
	let mut app = App::new();
	app.init_resource::<RecordedEntities>();
	app.add_plugins(DescendantCollectorPlugin::<HygieneTarget>::new(
		HierarchyRootPosition::Child,
	));
	app.add_systems(
		Startup,
		|mut commands: Commands, mut recorded: ResMut<RecordedEntities>| {
			let mut root_child = None;
			let mut leaf = None;
			let mut sibling = None;
			let target = commands
				.spawn(DescendantCollectorTarget::<HygieneTarget>::new())
				.with_children(|parent| {
					root_child = Some(
						parent
							.spawn(Name::new("RootChild"))
							.with_children(|rc| {
								rc.spawn(Name::new("Branch")).with_children(|branch| {
									leaf = Some(branch.spawn(Name::new("Leaf")).id());
									sibling = Some(branch.spawn(Name::new("Sibling")).id());
								});
							})
							.id(),
					);
				})
				.id();
			recorded.target = Some(target);
			recorded.root = root_child;
			recorded.first = leaf;
			recorded.second = sibling;
		},
	);

	app.update();

	let target_entity = app
		.world()
		.resource::<RecordedEntities>()
		.target
		.expect("target should be recorded");
	let expected_root = app
		.world()
		.resource::<RecordedEntities>()
		.root
		.expect("root should be recorded");
	let expected_leaf = app
		.world()
		.resource::<RecordedEntities>()
		.first
		.expect("leaf should be recorded");
	let expected_sibling = app
		.world()
		.resource::<RecordedEntities>()
		.second
		.expect("sibling should be recorded");

	let collected = app
		.world()
		.get::<HygieneTarget>(target_entity)
		.expect("HygieneTarget should be inserted");
	assert_eq!(collected.root, expected_root);
	assert_eq!(collected.leaf, expected_leaf);
	assert_eq!(collected.sibling, expected_sibling);
}

#[test]
fn omitted_struct_name_path_direct_and_generic_phantom_data_work() {
	let mut app = App::new();
	app.init_resource::<RecordedEntities>();
	app.add_plugins((
		DescendantCollectorPlugin::<DirectGenericTarget<TagA>>::new(HierarchyRootPosition::Direct),
		DescendantCollectorPlugin::<RootOnlyTarget<TagA>>::new(HierarchyRootPosition::Direct),
	));
	app.add_systems(
		Startup,
		|mut commands: Commands, mut recorded: ResMut<RecordedEntities>| {
			let mut node = None;
			let target = commands
				.spawn((
					DescendantCollectorTarget::<DirectGenericTarget<TagA>>::new(),
					DescendantCollectorTarget::<RootOnlyTarget<TagA>>::new(),
				))
				.with_children(|parent| {
					parent.spawn(Name::new("Sub")).with_children(|sub| {
						node = Some(sub.spawn(Name::new("Node")).id());
					});
				})
				.id();
			recorded.target = Some(target);
			recorded.first = node;
		},
	);

	app.update();

	let target_entity = app
		.world()
		.resource::<RecordedEntities>()
		.target
		.expect("target should be recorded");
	let expected_node = app
		.world()
		.resource::<RecordedEntities>()
		.first
		.expect("node should be recorded");

	let direct = app
		.world()
		.get::<DirectGenericTarget<TagA>>(target_entity)
		.expect("DirectGenericTarget should be inserted");
	assert_eq!(direct.root, target_entity);
	assert_eq!(direct.node, expected_node);
	assert_eq!(direct.marker, PhantomData);

	let root_only = app
		.world()
		.get::<RootOnlyTarget<TagA>>(target_entity)
		.expect("RootOnlyTarget should be inserted");
	assert_eq!(root_only.root, target_entity);
}

#[derive(Component, EntityCollectorTarget)]
struct SharedPrefixBacktrackingTarget {
	#[name_path("Group")]
	first_group: Entity,
	#[name_path("Group", "Branch", "Left")]
	left: Entity,
	#[name_path("Group", "Branch", "Right")]
	right: Entity,
	#[name_path("Group", "Branch", "Right")]
	right_alias: Entity,
}

#[test]
fn prefix_deduplication_preserves_duplicate_sibling_backtracking() {
	let mut app = App::new();
	app.init_resource::<RecordedEntities>();
	app.add_plugins(
		DescendantCollectorPlugin::<SharedPrefixBacktrackingTarget>::new(
			HierarchyRootPosition::Direct,
		),
	);
	app.add_systems(
		Startup,
		|mut commands: Commands, mut recorded: ResMut<RecordedEntities>| {
			let mut first_group = None;
			let mut left = None;
			let mut right = None;

			let target = commands
				.spawn(DescendantCollectorTarget::<SharedPrefixBacktrackingTarget>::new())
				.with_children(|root| {
					first_group = Some(
						root.spawn(Name::new("Group"))
							.with_children(|g1| {
								g1.spawn(Name::new("Branch")).with_children(|b1| {
									left = Some(b1.spawn(Name::new("Left")).id());
								});
							})
							.id(),
					);
					root.spawn(Name::new("Group")).with_children(|g2| {
						g2.spawn(Name::new("Branch")).with_children(|b2| {
							right = Some(b2.spawn(Name::new("Right")).id());
						});
					});
				})
				.id();

			recorded.target = Some(target);
			recorded.root = first_group;
			recorded.first = left;
			recorded.second = right;
		},
	);

	app.update();

	let world = app.world_mut();
	let mut query = world.query::<(Entity, &SharedPrefixBacktrackingTarget)>();
	let (entity, collected) = query
		.single(world)
		.expect("SharedPrefixBacktrackingTarget should be inserted");
	let recorded = world.resource::<RecordedEntities>();

	assert_eq!(Some(entity), recorded.target);
	assert_eq!(Some(collected.first_group), recorded.root);
	assert_eq!(Some(collected.left), recorded.first);
	assert_eq!(Some(collected.right), recorded.second);
	assert_eq!(collected.right_alias, collected.right);
}

#[derive(Component, EntityCollectorTarget)]
#[name_path("Armature")]
struct SceneArmatureTarget {
	#[name_path()]
	root: Entity,
	#[name_path("Bone.Root")]
	base: Entity,
	#[name_path("Bone.Root", "Bone.Neck")]
	neck: Entity,
	#[name_path("Bone.Root", "Bone.Neck", "Bone.Head")]
	head: Entity,
}

#[test]
fn scene_mode_resolves_through_unnamed_wrapper_and_shared_prefixes() {
	let mut app = App::new();
	app.init_resource::<RecordedEntities>();
	app.add_plugins(DescendantCollectorPlugin::<SceneArmatureTarget>::new(
		HierarchyRootPosition::Scene,
	));
	app.add_systems(
		Startup,
		|mut commands: Commands, mut recorded: ResMut<RecordedEntities>| {
			let mut armature = None;
			let mut base = None;
			let mut neck = None;
			let mut head = None;

			let target = commands
				.spawn((
					Name::new("Turret"),
					DescendantCollectorTarget::<SceneArmatureTarget>::new(),
				))
				.with_children(|turret| {
					turret.spawn(()).with_children(|scene_wrapper| {
						armature = Some(
							scene_wrapper
								.spawn(Name::new("Armature"))
								.with_children(|arm| {
									base = Some(
										arm.spawn(Name::new("Bone.Root"))
											.with_children(|bone_root| {
												neck = Some(
													bone_root
														.spawn(Name::new("Bone.Neck"))
														.with_children(|n| {
															head = Some(
																n.spawn(Name::new("Bone.Head"))
																	.id(),
															);
														})
														.id(),
												);
											})
											.id(),
									);
								})
								.id(),
						);
					});
				})
				.id();

			recorded.target = Some(target);
			recorded.root = armature;
			recorded.base = base;
			recorded.first = neck;
			recorded.second = head;
		},
	);

	app.update();

	let recorded = app.world().resource::<RecordedEntities>();
	let collected = app
		.world()
		.get::<SceneArmatureTarget>(recorded.target.expect("target should exist"))
		.expect("SceneArmatureTarget should be inserted");
	assert_eq!(Some(collected.root), recorded.root);
	assert_eq!(Some(collected.base), recorded.base);
	assert_eq!(Some(collected.neck), recorded.first);
	assert_eq!(Some(collected.head), recorded.second);
}
