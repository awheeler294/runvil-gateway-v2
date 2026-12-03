//! Saved conversations (S-10.18 to S-10.21), from outside: what the
//! running Gateway shows of them. Idle unload itself waits at least 60
//! seconds (S-10.15), so it is tested inside with a model's last-used
//! time moved back, and once with a real model at the end of feature 11.

use std::fs;

use gateway_fakes::llama::Control;

use super::tests::{NAME, finish, launch, setup, slots_dir, wait_for_list, wait_until};

#[test]
fn s1_1_s10_18_leftover_saved_conversations_are_deleted_at_start_up() {
    let setup = setup(
        "leftover_saved_conversations",
        &Control::default(),
        &[(NAME, "")],
        "",
    );
    let slots = slots_dir(&setup.home);
    fs::create_dir_all(&slots).unwrap();
    for name in ["resume-1a2b3c4d-slot0.bin", "resume-ffffffff-slot1.bin"] {
        fs::write(slots.join(name), b"a conversation").unwrap();
    }
    // Only `resume-*.bin` files go.
    fs::write(slots.join("notes.txt"), b"mine").unwrap();
    fs::create_dir(slots.join("resume-folder.bin")).unwrap();
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    wait_until("the leftover files are gone", || {
        (!slots.join("resume-1a2b3c4d-slot0.bin").exists()
            && !slots.join("resume-ffffffff-slot1.bin").exists())
        .then_some(())
    });
    assert!(slots.join("notes.txt").exists());
    assert!(slots.join("resume-folder.bin").is_dir());
    finish(setup, gateway);
}
