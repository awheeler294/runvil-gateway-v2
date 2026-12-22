use super::Fields;
use super::Given;
use super::Listing;
use super::Models;
use super::Remembered;
use super::Upstream;
use crate::llama::template_check::Thinking;
use crate::settings::GpuLayers;
use crate::settings::LocalModel;
use crate::settings::Written;
/// The entry of `m`: 12 layers, batch 64, a template.
fn entry() -> LocalModel {
    LocalModel {
        name: "m".to_owned(),
        source: "C:/models/m.gguf".to_owned(),
        gpu_layers: GpuLayers::Layers(12),
        n_batch: Some(64),
        chat_template: Some(Written::Text("{{ entry }}".to_owned())),
        ..LocalModel::default()
    }
}

fn given_batch(batch: u32) -> Given {
    Given {
        n_batch: Some(batch),
        ..Given::default()
    }
}

#[test]
fn s10_6_nothing_remembered_leaves_the_entry_as_it_is() {
    let models = Models::new(["m".to_owned()], 0);
    assert_eq!(models.in_effect("m", entry()), entry());
    assert_eq!(models.in_effect("other", entry()), entry());
    assert_eq!(Remembered::default().on(entry()), entry());
}

#[test]
fn s10_6_s11_7_a_call_s_settings_win_and_the_layers_are_always_its_own() {
    let given = Given {
        cache_type_k: Some(Written::Text("q8_0".to_owned())),
        cache_type_v: Some(Written::Text("q4_0".to_owned())),
        n_batch: Some(512),
        n_ubatch: Some(128),
        ctx_checkpoints: Some(3),
        cache_ram: Some(-1),
        memory_mapping: Some(Written::Text("none".to_owned())),
        chat_template: Some(Written::Text("{{ call }}".to_owned())),
        gpus: None,
        tensor_split: None,
    };
    let kept = Remembered::default().after(GpuLayers::Auto, Some(given.clone()));
    let model = kept.on(entry());
    // `"auto"` or left out by the call: fitting, whatever the entry says.
    assert_eq!(model.gpu_layers, GpuLayers::Auto);
    assert_eq!(model.cache_type_k, given.cache_type_k);
    assert_eq!(model.cache_type_v, given.cache_type_v);
    assert_eq!(model.n_batch, Some(512));
    assert_eq!(model.n_ubatch, Some(128));
    assert_eq!(model.ctx_checkpoints, Some(3));
    assert_eq!(model.cache_ram, Some(-1));
    assert_eq!(model.memory_mapping(), Some("none"));
    assert_eq!(model.chat_template(), Some("{{ call }}"));
    // What is not a load setting of the call stays the entry's.
    assert_eq!(model.source, entry().source);
}

#[test]
fn s10_6_a_call_giving_settings_replaces_all_of_the_last_call_s() {
    let first = Remembered::default().after(GpuLayers::Layers(3), Some(given_batch(512)));
    let given = Given {
        n_ubatch: Some(32),
        ..Given::default()
    };
    let second = first.after(GpuLayers::LlamaCpp, Some(given));
    let model = second.on(entry());
    // The first call's batch is no longer set by a call: the entry's.
    assert_eq!(model.n_batch, Some(64));
    assert_eq!(model.n_ubatch, Some(32));
    assert_eq!(model.gpu_layers, GpuLayers::LlamaCpp);
}

#[test]
fn s11_7_a_call_giving_only_layers_keeps_the_other_remembered_settings() {
    let first = Remembered::default().after(GpuLayers::Layers(3), Some(given_batch(512)));
    let second = first.after(GpuLayers::Auto, None);
    let model = second.on(entry());
    assert_eq!(model.n_batch, Some(512));
    assert_eq!(model.gpu_layers, GpuLayers::Auto);
    assert_eq!(model.chat_template(), Some("{{ entry }}"));
}

#[test]
fn s10_6_a_failed_call_is_dropped_and_a_successful_one_kept() {
    let models = Models::new(["m".to_owned()], 0);
    let first = models.called("m", GpuLayers::Layers(3), Some(given_batch(512)));
    // A call counts from the moment it begins.
    assert_eq!(models.in_effect("m", entry()).n_batch, Some(512));
    first.end(true);
    let second = models.called("m", GpuLayers::Auto, Some(given_batch(1024)));
    assert_eq!(models.in_effect("m", entry()).n_batch, Some(1024));
    // The call failed: back to what was before it.
    second.end(false);
    assert_eq!(models.in_effect("m", entry()).n_batch, Some(512));
    assert_eq!(
        models.in_effect("m", entry()).gpu_layers,
        GpuLayers::Layers(3)
    );
}

#[test]
fn s10_6_overlapping_calls_never_undo_each_other() {
    let models = Models::new(["m".to_owned()], 0);
    let first = models.called("m", GpuLayers::Layers(1), Some(given_batch(128)));
    let second = models.called("m", GpuLayers::Layers(2), Some(given_batch(256)));
    assert!(models.earlier_call("m", second.number()));
    assert!(!models.earlier_call("m", first.number()));
    // The first call's own load does not see the later call's settings.
    assert_eq!(
        models
            .in_effect_for("m", entry(), Some(first.number()))
            .n_batch,
        Some(128)
    );
    // The first fails: the second's settings stay.
    first.end(false);
    assert!(!models.earlier_call("m", second.number()));
    assert_eq!(models.in_effect("m", entry()).n_batch, Some(256));
    second.end(true);
    assert_eq!(models.in_effect("m", entry()).n_batch, Some(256));
    // Both fail, the later one last: back to the entry's, never the
    // first call's failed settings.
    let first = models.called("m", GpuLayers::Auto, Some(given_batch(8)));
    let second = models.called("m", GpuLayers::Auto, Some(given_batch(16)));
    first.end(false);
    second.end(false);
    assert_eq!(models.in_effect("m", entry()).n_batch, Some(256));
    // A later call that succeeds before an earlier one ends: the earlier
    // one, ending well, comes before it.
    let first = models.called("m", GpuLayers::Auto, Some(given_batch(32)));
    let second = models.called("m", GpuLayers::Auto, Some(given_batch(48)));
    second.end(true);
    first.end(true);
    assert_eq!(models.in_effect("m", entry()).n_batch, Some(48));
}

#[tokio::test]
async fn s10_6_a_call_whose_load_breaks_off_still_ends() {
    let models = Models::new(["m".to_owned()], 0);
    let first = models.called("m", GpuLayers::Auto, Some(given_batch(8)));
    let second = models.called("m", GpuLayers::Auto, Some(given_batch(16)));
    // The first call's load task ends abnormally, never ending the call.
    let broken = tokio::spawn(async move {
        let _held = first;
        panic!("the load broke off");
    })
    .await;
    assert!(broken.is_err());
    // It counts as failed: the second call no longer waits for it.
    assert!(!models.earlier_call("m", second.number()));
    second.end(true);
    assert_eq!(models.in_effect("m", entry()).n_batch, Some(16));
}

#[test]
fn s10_27_a_removed_entry_forgets_its_remembered_settings() {
    let models = Models::new(["m".to_owned()], 0);
    let ended = models.called("m", GpuLayers::Layers(3), Some(given_batch(512)));
    ended.end(true);
    let under_way = models.called("m", GpuLayers::Layers(4), Some(given_batch(64)));
    models.removing("m");
    assert_eq!(models.in_effect("m", entry()), entry());
    // A call that ends meanwhile keeps nothing for a removed entry.
    under_way.end(true);
    assert_eq!(models.in_effect("m", entry()), entry());
    // Added back by an apply: still forgotten.
    models.know("m");
    assert_eq!(models.in_effect("m", entry()), entry());
}

#[test]
fn s10_7_reload_required_compares_the_settings_in_effect() {
    let models = Models::new(["m".to_owned()], 0);
    let started = entry();
    models.launched("m", &started);
    let listing = Listing {
        context: None,
        thinking: Thinking::Never,
        own_limit: None,
        fields: Fields::of(&started, false),
        file: super::FileFacts::default(),
    };
    let upstream = Upstream {
        port: 4321,
        key: "server-key".to_owned(),
        template: None,
        words: crate::llama::words::Cell::default(),
    };
    assert!(models.ready("m", listing, upstream));
    assert!(!models.reload_required("m", Some(&entry())));
    // A call that succeeded with other settings: the entry now differs
    // from what it would start with.
    let call = models.called("m", GpuLayers::Auto, None);
    call.end(true);
    assert!(models.reload_required("m", Some(&entry())));
}

#[test]
fn s10_6_s12_11_gpus_and_tensor_split_are_remembered_and_cleared() {
    let with_choice = || {
        let mut model = entry();
        model.gpus = vec![1, 0];
        model.tensor_split = Some(vec![3.0, 1.5]);
        model
    };
    // A call giving `gpus: []` and no `tensor_split` clears the choice.
    let cleared = Remembered::default().after(
        GpuLayers::Layers(3),
        Some(Given {
            gpus: Some(vec![]),
            ..Given::default()
        }),
    );
    let model = cleared.on(with_choice());
    assert_eq!(model.gpus, Vec::<i64>::new());
    assert_eq!(model.tensor_split, None);

    // A call giving only cards leaves the entry's tensor_split.
    let cards = Remembered::default().after(
        GpuLayers::Auto,
        Some(Given {
            gpus: Some(vec![2]),
            ..Given::default()
        }),
    );
    let model = cards.on(with_choice());
    assert_eq!(model.gpus, vec![2]);
    assert_eq!(model.tensor_split, Some(vec![3.0, 1.5]));

    // A call giving only tensor_split leaves the entry's cards.
    let split = Remembered::default().after(
        GpuLayers::Auto,
        Some(Given {
            tensor_split: Some(vec![2.0, 1.0]),
            ..Given::default()
        }),
    );
    let model = split.on(with_choice());
    assert_eq!(model.gpus, vec![1, 0]);
    assert_eq!(model.tensor_split, Some(vec![2.0, 1.0]));

    // A later call replaces all of the last call's card settings.
    let first = Remembered::default().after(
        GpuLayers::Auto,
        Some(Given {
            gpus: Some(vec![0]),
            tensor_split: Some(vec![1.0]),
            ..Given::default()
        }),
    );
    let second = first.after(
        GpuLayers::Auto,
        Some(Given {
            tensor_split: Some(vec![4.0, 1.0]),
            ..Given::default()
        }),
    );
    let model = second.on(with_choice());
    assert_eq!(model.gpus, vec![1, 0]);
    assert_eq!(model.tensor_split, Some(vec![4.0, 1.0]));
    // A call giving only layers keeps the other remembered settings (S-11.7).
    let none = second.after(GpuLayers::Layers(2), None);
    let model = none.on(with_choice());
    assert_eq!(model.gpus, vec![1, 0]);
    assert_eq!(model.tensor_split, Some(vec![4.0, 1.0]));
}

#[test]
fn s10_6_s12_11_a_failed_call_reverts_the_cards_and_tensor_split() {
    let models = Models::new(["m".to_owned()], 0);
    let mut entry = entry();
    entry.gpus = vec![1];
    entry.tensor_split = Some(vec![1.0]);
    let first = models.called(
        "m",
        GpuLayers::Auto,
        Some(Given {
            gpus: Some(vec![0]),
            tensor_split: Some(vec![2.0]),
            ..Given::default()
        }),
    );
    assert_eq!(models.in_effect("m", entry.clone()).gpus, vec![0]);
    assert_eq!(
        models.in_effect("m", entry.clone()).tensor_split,
        Some(vec![2.0])
    );
    let failed = models.called(
        "m",
        GpuLayers::Auto,
        Some(Given {
            gpus: Some(vec![]),
            ..Given::default()
        }),
    );
    assert_eq!(models.in_effect("m", entry.clone()).tensor_split, None);
    failed.end(false);
    assert_eq!(models.in_effect("m", entry.clone()).gpus, vec![0]);
    assert_eq!(
        models.in_effect("m", entry.clone()).tensor_split,
        Some(vec![2.0])
    );
    first.end(true);
    assert_eq!(models.in_effect("m", entry).gpus, vec![0]);
}

#[test]
fn s10_6_s12_11_in_effect_with_replaces_the_last_calls_settings() {
    let entry = LocalModel {
        gpus: vec![0, 1],
        ..entry()
    };
    // A call giving cards and a split, then a call giving only cards: the
    // old split is gone, and the entry's cards are the base.
    let models = Models::new(["m".to_owned()], 0);
    let first = models.called(
        "m",
        GpuLayers::Auto,
        Some(Given {
            gpus: Some(vec![0]),
            tensor_split: Some(vec![3.0]),
            ..Given::default()
        }),
    );
    first.end(true);
    let second = Given {
        gpus: Some(vec![0, 1]),
        ..Given::default()
    };
    let effective = models.in_effect_with("m", entry.clone(), GpuLayers::Layers(2), Some(&second));
    assert_eq!(effective.gpu_layers, GpuLayers::Layers(2));
    assert_eq!(effective.gpus, vec![0, 1]);
    assert_eq!(effective.tensor_split, None);

    // Reverse: a call giving only a split, then a call giving only cards:
    // the old split is gone and the entry's cards win.
    let models = Models::new(["m".to_owned()], 0);
    let first = models.called(
        "m",
        GpuLayers::Auto,
        Some(Given {
            tensor_split: Some(vec![3.0, 1.0]),
            ..Given::default()
        }),
    );
    first.end(true);
    let second = Given {
        gpus: Some(vec![0]),
        ..Given::default()
    };
    let effective = models.in_effect_with("m", entry.clone(), GpuLayers::Auto, Some(&second));
    assert_eq!(effective.gpus, vec![0]);
    assert_eq!(effective.tensor_split, None);

    // A call giving only layers keeps the previous remembered settings.
    let models = Models::new(["m".to_owned()], 0);
    let first = models.called(
        "m",
        GpuLayers::Auto,
        Some(Given {
            gpus: Some(vec![0]),
            tensor_split: Some(vec![3.0]),
            ..Given::default()
        }),
    );
    first.end(true);
    let effective = models.in_effect_with("m", entry.clone(), GpuLayers::Layers(4), None);
    assert_eq!(effective.gpu_layers, GpuLayers::Layers(4));
    assert_eq!(effective.gpus, vec![0]);
    assert_eq!(effective.tensor_split, Some(vec![3.0]));

    // A failed call is dropped: the earlier success is back in effect, and
    // the next call starts from the entry, not the failed or earlier call.
    let failed_given = Given {
        gpus: Some(vec![0, 1]),
        ..Given::default()
    };
    let failed = models.called("m", GpuLayers::Auto, Some(failed_given.clone()));
    let effective = models.in_effect_with("m", entry.clone(), GpuLayers::Auto, Some(&failed_given));
    assert_eq!(effective.gpus, vec![0, 1]);
    assert_eq!(effective.tensor_split, None);
    failed.end(false);
    let effective = models.in_effect("m", entry.clone());
    assert_eq!(effective.gpus, vec![0]);
    assert_eq!(effective.tensor_split, Some(vec![3.0]));
    let next_given = Given {
        tensor_split: Some(vec![4.0, 1.0]),
        ..Given::default()
    };
    let effective = models.in_effect_with("m", entry, GpuLayers::Auto, Some(&next_given));
    assert_eq!(effective.gpus, vec![0, 1]);
    assert_eq!(effective.tensor_split, Some(vec![4.0, 1.0]));
}
