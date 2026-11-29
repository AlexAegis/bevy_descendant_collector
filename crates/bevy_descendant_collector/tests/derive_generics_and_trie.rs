use core::marker::PhantomData;

use bevy_app::{App, Startup};
use bevy_descendant_collector::{
	DescendantCollectorPlugin, DescendantCollectorTarget, EntityCollectorTarget,
	HierarchyRootPosition, find_named_entity,
};
use bevy_ecs::{
	component::{Component, Mutable, StorageType},
	entity::Entity,
	hierarchy::Children,
	name::Name,
	resource::Resource,
	system::{Commands, ResMut},
};

#[derive(Resource, Default)]
struct RecordedTarget {
	target: Option<Entity>,
	leaf: Option<Entity>,
}

struct TagMarker;

#[derive(Clone, Copy)]
struct CopyTag;

#[derive(Component, EntityCollectorTarget)]
struct UnboundedTarget<T> {
	#[name_path("Leaf")]
	leaf: Entity,
	marker: PhantomData<T>,
}

#[derive(Component, EntityCollectorTarget)]
struct LifetimeTarget<'a: 'static, T: Send + Sync + 'static> {
	#[name_path("Leaf")]
	leaf: Entity,
	marker: PhantomData<&'a T>,
}

#[derive(EntityCollectorTarget)]
struct UnboundedLifetimeTarget<'a, T> {
	#[name_path("Leaf")]
	leaf: Entity,
	marker: PhantomData<&'a T>,
}

impl<T: Send + Sync + 'static> Component for UnboundedLifetimeTarget<'static, T> {
	const STORAGE_TYPE: StorageType = StorageType::Table;
	type Mutability = Mutable;
}

#[derive(Component, EntityCollectorTarget)]
struct ConstWhereTarget<T, const N: usize>
where
	T: Copy,
{
	#[name_path("Leaf")]
	leaf: Entity,
	marker: PhantomData<T>,
}

#[derive(Component, EntityCollectorTarget)]
struct ConstOnlyTarget<const N: usize> {
	#[name_path("Leaf")]
	leaf: Entity,
}

#[derive(EntityCollectorTarget)]
struct ConditionalConstTarget<const N: usize> {
	#[name_path("Leaf")]
	leaf: Entity,
}

impl Component for ConditionalConstTarget<1> {
	const STORAGE_TYPE: StorageType = StorageType::Table;
	type Mutability = Mutable;
}

#[test]
fn generic_structs_with_unbounded_type_lifetime_const_and_where_collect() {
	let mut app = App::new();
	app.init_resource::<RecordedTarget>();
	app.add_plugins((
		DescendantCollectorPlugin::<UnboundedTarget<TagMarker>>::new(HierarchyRootPosition::Direct),
		DescendantCollectorPlugin::<LifetimeTarget<'static, TagMarker>>::new(
			HierarchyRootPosition::Direct,
		),
		DescendantCollectorPlugin::<UnboundedLifetimeTarget<'static, TagMarker>>::new(
			HierarchyRootPosition::Direct,
		),
		DescendantCollectorPlugin::<ConstWhereTarget<CopyTag, 4>>::new(
			HierarchyRootPosition::Direct,
		),
		DescendantCollectorPlugin::<ConstOnlyTarget<8>>::new(HierarchyRootPosition::Direct),
		DescendantCollectorPlugin::<ConditionalConstTarget<1>>::new(HierarchyRootPosition::Direct),
	));
	app.add_systems(
		Startup,
		|mut commands: Commands, mut recorded: ResMut<RecordedTarget>| {
			let mut leaf = None;
			let target = commands
				.spawn((
					DescendantCollectorTarget::<UnboundedTarget<TagMarker>>::new(),
					DescendantCollectorTarget::<LifetimeTarget<'static, TagMarker>>::new(),
					DescendantCollectorTarget::<UnboundedLifetimeTarget<'static, TagMarker>>::new(),
					DescendantCollectorTarget::<ConstWhereTarget<CopyTag, 4>>::new(),
					DescendantCollectorTarget::<ConstOnlyTarget<8>>::new(),
					DescendantCollectorTarget::<ConditionalConstTarget<1>>::new(),
				))
				.with_children(|root| {
					leaf = Some(root.spawn(Name::new("Leaf")).id());
				})
				.id();
			recorded.target = Some(target);
			recorded.leaf = leaf;
		},
	);

	app.update();

	let recorded = app.world().resource::<RecordedTarget>();
	let target_entity = recorded.target.expect("target should be recorded");
	let expected_leaf = recorded.leaf.expect("leaf should be recorded");

	let unbounded = app
		.world()
		.get::<UnboundedTarget<TagMarker>>(target_entity)
		.expect("UnboundedTarget should be inserted");
	assert_eq!(unbounded.leaf, expected_leaf);
	assert_eq!(unbounded.marker, PhantomData);

	let lifetime = app
		.world()
		.get::<LifetimeTarget<'static, TagMarker>>(target_entity)
		.expect("LifetimeTarget should be inserted");
	assert_eq!(lifetime.leaf, expected_leaf);
	assert_eq!(lifetime.marker, PhantomData);

	let unbounded_lifetime = app
		.world()
		.get::<UnboundedLifetimeTarget<'static, TagMarker>>(target_entity)
		.expect("UnboundedLifetimeTarget should be inserted");
	assert_eq!(unbounded_lifetime.leaf, expected_leaf);
	assert_eq!(unbounded_lifetime.marker, PhantomData);

	let const_where = app
		.world()
		.get::<ConstWhereTarget<CopyTag, 4>>(target_entity)
		.expect("ConstWhereTarget should be inserted");
	assert_eq!(const_where.leaf, expected_leaf);
	assert_eq!(const_where.marker, PhantomData);

	let const_only = app
		.world()
		.get::<ConstOnlyTarget<8>>(target_entity)
		.expect("ConstOnlyTarget should be inserted");
	assert_eq!(const_only.leaf, expected_leaf);

	let conditional_const = app
		.world()
		.get::<ConditionalConstTarget<1>>(target_entity)
		.expect("ConditionalConstTarget should be inserted");
	assert_eq!(conditional_const.leaf, expected_leaf);
}

#[derive(Component, EntityCollectorTarget)]
struct CompressedPrefixTrieTarget {
	#[name_path("A", "B", "C", "D", "X")]
	x: Entity,
	#[name_path("A", "B", "C", "D", "Y")]
	y: Entity,
	#[name_path("A", "B", "W")]
	w: Entity,
}

#[test]
fn compressed_multi_segment_prefixes_match_find_named_entity_across_three_duplicate_siblings() {
	let mut app = App::new();
	app.init_resource::<RecordedTarget>();
	app.add_plugins(
		DescendantCollectorPlugin::<CompressedPrefixTrieTarget>::new(HierarchyRootPosition::Direct),
	);
	app.add_systems(
		Startup,
		|mut commands: Commands, mut recorded: ResMut<RecordedTarget>| {
			let target = commands
				.spawn(DescendantCollectorTarget::<CompressedPrefixTrieTarget>::new())
				.with_children(|root| {
					root.spawn(Name::new("A")).with_children(|a1| {
						a1.spawn(Name::new("B")).with_children(|b1| {
							b1.spawn(Name::new("DeadEnd"));
						});
					});
					root.spawn(Name::new("A")).with_children(|a2| {
						a2.spawn(Name::new("B")).with_children(|b2| {
							b2.spawn(Name::new("W"));
							b2.spawn(Name::new("C"));
							b2.spawn(Name::new("C")).with_children(|c2| {
								c2.spawn(Name::new("D")).with_children(|d| {
									d.spawn(Name::new("X"));
								});
							});
							b2.spawn(Name::new("C")).with_children(|c3| {
								c3.spawn(Name::new("D")).with_children(|d| {
									d.spawn(Name::new("Other"));
								});
							});
						});
					});
					root.spawn(Name::new("A")).with_children(|a3| {
						a3.spawn(Name::new("B")).with_children(|b3| {
							b3.spawn(Name::new("C")).with_children(|c| {
								c.spawn(Name::new("D")).with_children(|d| {
									d.spawn(Name::new("Y"));
								});
							});
						});
					});
				})
				.id();
			recorded.target = Some(target);
		},
	);

	app.update();

	let world = app.world_mut();
	let target_entity = world
		.resource::<RecordedTarget>()
		.target
		.expect("target should be recorded");
	let collected_x;
	let collected_y;
	let collected_w;
	{
		let collected = world
			.get::<CompressedPrefixTrieTarget>(target_entity)
			.expect("CompressedPrefixTrieTarget should be inserted");
		collected_x = collected.x;
		collected_y = collected.y;
		collected_w = collected.w;
	}

	let mut query_state = world.query::<(Entity, Option<&Name>, Option<&Children>)>();
	let query = query_state.query(world);

	assert_eq!(
		Some(collected_x),
		find_named_entity(target_entity, &query, &["A", "B", "C", "D", "X"])
	);
	assert_eq!(
		Some(collected_y),
		find_named_entity(target_entity, &query, &["A", "B", "C", "D", "Y"])
	);
	assert_eq!(
		Some(collected_w),
		find_named_entity(target_entity, &query, &["A", "B", "W"])
	);
	assert_eq!(
		find_named_entity(target_entity, &query, &["A", "B", "C", "Missing"]),
		None
	);
}
