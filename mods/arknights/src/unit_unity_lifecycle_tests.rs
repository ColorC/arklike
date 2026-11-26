use crate::{
    ability_context::Reference,
    event::Side,
    unity_object::Key,
    world::finish,
};

fn enemy() -> (crate::battle::Battle<crate::event::NullSink>, crate::world::Uid) {
    crate::c21_tests::battle_with_enemy().expect("real factory-created enemy fixture")
}

#[test]
fn production_creation_publishes_a_boolean_fact_without_fabricating_a_pointer() {
    let (b, uid) = enemy();
    assert_eq!(b.unit_unity_nonnull(uid), Ok(true));
    let arena = &b.controller_life.unity;
    let object = arena.resolve(Key::Reference(Reference::Entity { owner: uid })).unwrap();
    let fields = &arena.objects[&object];
    assert_eq!(fields.cached_ptr.read(), None);
    assert_eq!(fields.cached_ptr_nonzero.read(), Some(true));
    assert!(arena.class.read().is_none(), "Unit binding does not fabricate native CLR metadata");
}

#[test]
fn finished_registered_unit_is_present_but_recycled_unit_is_outside_provenance() {
    let (mut b, uid) = enemy();
    b.world.alive[uid as usize] = false;
    b.native_destroy_finished_entity(uid, finish::HP_ZERO).unwrap();
    let wait = b.world.bobjects[uid as usize].recycle_wait.unwrap();
    assert_eq!(b.unit_unity_nonnull(uid), Ok(true));
    for _ in 0..wait.remaining_frames {
        b.native_bobject_recycle_tick(uid, wait.coroutine).unwrap();
    }
    assert!(!b.world.bobject_is_valid(uid).unwrap());
    assert!(b.unit_unity_nonnull(uid).unwrap_err().contains("registration provenance"));
    let object = b.controller_life.unity.resolve(Key::Reference(Reference::Entity { owner: uid })).unwrap();
    assert_eq!(b.controller_life.unity.objects[&object].cached_ptr_nonzero.read(), Some(true),
        "pool recycling is not Unity destruction; old fact is retained but getter refuses it");
}

#[test]
fn raw_world_registration_and_instance_uid_do_not_create_unity_existence() {
    let (mut b, existing) = enemy();
    let u = existing as usize;
    let uid = b.world.spawn(Side::Enemy, b.world.class[u], b.world.pos[u], b.world.attrs[u]);
    assert!(b.world.bobject_is_valid(uid).unwrap());
    assert!(b.world.registered_units.contains(&uid));
    assert!(b.unit_unity_nonnull(uid).unwrap_err().contains("identity binding"));
    assert!(b.publish_unit_unity_created(uid).unwrap_err().contains("factory source"));
    b.world.unit_meta[uid as usize].native_kind = "Enemy";
    assert!(b.publish_unit_unity_created(uid).unwrap_err().contains("runtime data missing"));
}

#[test]
fn zero_unknown_and_conflicting_pointer_facts_are_distinct_from_alive_and_uid() {
    let (mut b, uid) = enemy();
    let object = b.controller_life.unity.resolve(Key::Reference(Reference::Entity { owner: uid })).unwrap();
    b.controller_life.unity.objects.insert(object, Default::default());
    assert!(b.unit_unity_nonnull(uid).unwrap_err().contains("nonzero fact producer"));
    let fields = b.controller_life.unity.fields(object);
    fields.cached_ptr_nonzero.write(false);
    assert!(b.world.alive[uid as usize]);
    assert!(b.world.bobject_is_valid(uid).unwrap());
    assert_eq!(b.unit_unity_nonnull(uid), Ok(false));
    fields.cached_ptr.write(0x8000_0000_0000_0000);
    assert!(b.unit_unity_nonnull(uid).unwrap_err().contains("disagree"));
    fields.cached_ptr_nonzero.write(true);
    b.world.alive[uid as usize] = false;
    b.world.bobjects[uid as usize].nonzero_uid = false;
    assert_eq!(b.unit_unity_nonnull(uid), Ok(true));
}
