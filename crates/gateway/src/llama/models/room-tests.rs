use crate::llama::models::{Models, State};

fn models() -> Models {
    Models::new(["a".to_owned(), "b".to_owned(), "c".to_owned()], 0)
}

#[test]
fn s10_11_the_slots_are_the_other_models_that_occupy_room() {
    let models = models();
    assert!(models.room_slots("a").is_empty());
    models.try_begin("b", State::Loading);
    models.try_begin("c", State::Downloading);
    let slots = models.room_slots("a");
    assert_eq!(slots.len(), 2);
    assert!(
        slots.iter().all(|slot| !slot.candidate),
        "loading is no candidate"
    );
    assert_eq!(models.room_slots("b").len(), 1);
}

#[test]
fn s10_11_a_model_that_is_not_ready_is_not_evicted_by_name() {
    let models = models();
    assert!(models.evict_named("a").is_none());
    models.try_begin("b", State::Loading);
    assert!(models.evict_named("b").is_none());
}
