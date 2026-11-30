//! Putting the new Gateway in (steps 3, 5 and 6): the backup rules, never
//! deleting or overwriting a backup, the safe copy and putting everything
//! back on a failure.

use std::fs;

use swap_installer::ask::{Answer, Topic};
use swap_installer::find::{BACKUP, GATEWAY, NEW, SWITCHER, WORKSHOP};
use swap_installer::swap::{self, InPlace, Move};
use swap_installer::{Outcome, payload};

use crate::support::{
    Stage, WORKSHOPS, WORKSHOPS_UPDATED, append, dated_backup, ours, workshop_install, yes,
};

#[test]
fn the_first_swap_keeps_workshops_gateway_as_the_backup() {
    let stage = Stage::new("first_swap");
    workshop_install(&stage);
    let before = stage.snapshot();
    let (outcome, asked) = stage.run(&ours("build 1"), true);
    assert_eq!(
        outcome,
        Outcome::Done {
            kept_older: None,
            runvil_copy: None
        }
    );
    assert!(
        outcome
            .message()
            .starts_with("Done. Start Workshop as usual")
    );
    assert_eq!(asked.len(), 1);
    assert!(
        asked[0].contains(
            "

Put the new Runvil Gateway"
        ),
        "{asked:?}"
    );
    assert!(asked[0].contains(&stage.install().display().to_string()));
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
    assert_eq!(stage.read(BACKUP), WORKSHOPS);
    // Only the Gateway file changed: everything else is as it was.
    let mut expected = before;
    let gateway = stage.file(GATEWAY);
    let relative = |path: &std::path::Path| path.strip_prefix(stage.root()).unwrap().to_owned();
    expected.insert(relative(&gateway), ours("build 1"));
    expected.insert(relative(&stage.file(BACKUP)), WORKSHOPS.to_vec());
    // The kept switcher is the installer's own file.
    expected.insert(
        relative(&stage.file(SWITCHER)),
        std::fs::read(stage.root().join("Swap.exe")).unwrap(),
    );
    assert_eq!(stage.snapshot(), expected);
}

#[test]
fn answering_no_changes_nothing() {
    let stage = Stage::new("answer_no");
    workshop_install(&stage);
    let before = stage.snapshot();
    let (outcome, _) = stage.run(&ours("build 1"), false);
    assert!(
        matches!(outcome, Outcome::NotConfirmed { .. }),
        "{outcome:?}"
    );
    assert!(outcome.message().ends_with("Nothing was changed."));
    assert_eq!(stage.snapshot(), before);
}

#[test]
fn a_damaged_installer_changes_nothing() {
    let stage = Stage::new("damaged");
    workshop_install(&stage);
    let before = stage.snapshot();
    let mut file = append(b"stand-in installer program", &ours("build 1"));
    file[30] ^= 0x01;
    let installer = stage.root().join("Swap.exe");
    fs::write(&installer, file).unwrap();
    let outcome = swap_installer::run(&installer, &stage.environment(), &mut yes);
    assert_eq!(outcome, Outcome::Damaged);
    assert_eq!(
        outcome.message(),
        "This file is damaged. Download it again."
    );
    assert_eq!(stage.snapshot(), before);
}

#[test]
fn a_second_swap_with_another_build_leaves_the_backup_alone() {
    let stage = Stage::new("second_swap");
    workshop_install(&stage);
    stage.run(&ours("build 1"), true);
    let (outcome, asked) = stage.run(&ours("build 2"), true);
    assert_eq!(
        outcome,
        Outcome::Done {
            kept_older: None,
            runvil_copy: None
        }
    );
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(stage.read(GATEWAY), ours("build 2"));
    assert_eq!(stage.read(BACKUP), WORKSHOPS);
    assert_eq!(
        stage.names(),
        [SWITCHER, GATEWAY, BACKUP, "runvil-workshop.exe"]
    );
}

#[test]
fn the_same_build_already_in_place_changes_nothing() {
    // Run again with --yes's answers: it offers to switch back, and --yes
    // never does.
    let stage = Stage::new("already_in_place");
    workshop_install(&stage);
    stage.run(&ours("build 1"), true);
    let before = stage.snapshot();
    let (outcome, asked) = stage.run(&ours("build 1"), true);
    assert_eq!(
        outcome,
        Outcome::AlreadyInPlace {
            folder: stage.install(),
            backup: true
        }
    );
    assert!(outcome.succeeded());
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].contains("Switch back"), "{asked:?}");
    assert_eq!(stage.snapshot(), before);
}

#[test]
fn after_a_runvil_update_the_older_backup_is_kept_under_a_dated_name() {
    let stage = Stage::new("runvil_update");
    workshop_install(&stage);
    stage.run(&ours("build 1"), true);
    // Runvil updated itself: its installer copied its own Gateway back.
    stage.put(GATEWAY, WORKSHOPS_UPDATED);
    let before = stage.snapshot();
    let (outcome, _) = stage.run(&ours("build 2"), true);
    let dated = dated_backup(&stage).expect("the older backup is kept");
    assert_eq!(
        outcome,
        Outcome::Done {
            kept_older: Some(stage.file(&dated)),
            runvil_copy: None
        }
    );
    assert!(
        outcome
            .message()
            .contains(&stage.file(&dated).display().to_string())
    );
    let stamp = &dated[BACKUP.len() + 1..];
    assert_eq!(stamp.len(), "2026-11-27-031500".len(), "{dated}");
    assert_eq!(stage.read(&dated), WORKSHOPS);
    assert_eq!(stage.read(BACKUP), WORKSHOPS_UPDATED);
    assert_eq!(stage.read(GATEWAY), ours("build 2"));
    nothing_was_deleted(&before, &stage, &[ours("build 1")]);
}

#[test]
fn an_unmarked_gateway_in_place_never_overwrites_the_backup() {
    // A new Gateway put in before Gateways carried the mark looks like
    // Workshop's own: Workshop's real one, the backup, is still kept.
    let stage = Stage::new("unmarked_new");
    stage.put(GATEWAY, b"a new Gateway built before the mark");
    stage.put(BACKUP, WORKSHOPS);
    let before = stage.snapshot();
    let (outcome, _) = stage.run(&ours("build 1"), true);
    assert!(
        matches!(
            outcome,
            Outcome::Done {
                kept_older: Some(_),
                ..
            }
        ),
        "{outcome:?}"
    );
    let dated = dated_backup(&stage).unwrap();
    assert_eq!(stage.read(&dated), WORKSHOPS);
    nothing_was_deleted(&before, &stage, &[]);
}

#[test]
fn an_older_backup_is_never_overwritten_by_another_dated_one() {
    let stage = Stage::new("dated_taken");
    stage.put(GATEWAY, WORKSHOPS_UPDATED);
    stage.put(BACKUP, WORKSHOPS);
    let stamp = "2026-11-27-031500";
    stage.put(&format!("{BACKUP}.{stamp}"), b"an even older backup");
    let payload = payload::parse(&append(b"x", &ours("build 1"))).unwrap();
    let found = swap::read_state(&stage.install(), &payload).unwrap();
    let kept = swap::put_in(&stage.install(), &payload, found, stamp).unwrap();
    let kept = kept.unwrap();
    assert_ne!(kept, stage.file(&format!("{BACKUP}.{stamp}")));
    assert_eq!(fs::read(&kept).unwrap(), WORKSHOPS);
    assert_eq!(
        stage.read(&format!("{BACKUP}.{stamp}")),
        b"an even older backup"
    );
}

#[test]
fn a_new_gateway_without_a_backup_asks_before_going_on() {
    let stage = Stage::new("no_backup");
    stage.put(GATEWAY, &ours("build 1"));
    let before = stage.snapshot();
    let (outcome, asked) = stage.run_with(&ours("build 2"), &[Answer::Yes, Answer::No]);
    assert!(
        matches!(outcome, Outcome::NotConfirmed { .. }),
        "{outcome:?}"
    );
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1].topic, Topic::NoBackup);
    assert!(asked[1].text.contains("Runvil reinstall"), "{asked:?}");
    assert_eq!(stage.snapshot(), before);

    let (outcome, asked) = stage.run(&ours("build 2"), true);
    assert_eq!(
        outcome,
        Outcome::Done {
            kept_older: None,
            runvil_copy: None
        }
    );
    assert_eq!(asked.len(), 2);
    assert_eq!(stage.read(GATEWAY), ours("build 2"));
    assert!(!stage.file(BACKUP).exists());
}

#[test]
fn a_kept_original_with_no_gateway_in_place_gets_the_new_one() {
    let stage = Stage::new("only_original_swap");
    stage.put(BACKUP, WORKSHOPS);
    let (outcome, _) = stage.run(&ours("build 1"), true);
    assert_eq!(
        outcome,
        Outcome::Done {
            kept_older: None,
            runvil_copy: None
        }
    );
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
    assert_eq!(stage.read(BACKUP), WORKSHOPS);
}

#[test]
fn something_in_the_way_of_the_new_file_changes_nothing() {
    let stage = Stage::new("new_in_the_way");
    workshop_install(&stage);
    fs::create_dir(stage.file(NEW)).unwrap();
    fs::write(stage.file(NEW).join("keep.txt"), "kept").unwrap();
    let before = stage.snapshot();
    let (outcome, _) = stage.run(&ours("build 1"), true);
    let Outcome::Failed { detail } = &outcome else {
        panic!("{outcome:?}");
    };
    assert!(detail.contains("Nothing was changed"), "{detail}");
    assert_eq!(stage.snapshot(), before);
    assert!(stage.file(NEW).is_dir());
}

#[test]
fn the_states_are_told_apart() {
    let stage = Stage::new("states");
    let payload = payload::parse(&append(b"x", &ours("build 1"))).unwrap();
    let state_of = |stage: &Stage| swap::read_state(&stage.install(), &payload).unwrap();
    stage.put(BACKUP, WORKSHOPS);
    let found = state_of(&stage);
    assert_eq!(found.gateway, InPlace::Nothing);
    assert!(found.backup);
    stage.put(GATEWAY, WORKSHOPS);
    assert_eq!(state_of(&stage).gateway, InPlace::Workshops);
    stage.put(GATEWAY, &ours("build 0"));
    assert_eq!(
        state_of(&stage).gateway,
        InPlace::Ours { same_build: false }
    );
    stage.put(GATEWAY, &ours("build 1"));
    assert_eq!(state_of(&stage).gateway, InPlace::Ours { same_build: true });
    // Another backup's bytes make another state.
    let before = state_of(&stage);
    stage.put(BACKUP, WORKSHOPS_UPDATED);
    assert_ne!(state_of(&stage), before);
}

#[test]
fn a_failed_rename_puts_the_earlier_ones_back() {
    let stage = Stage::new("undo");
    stage.put("a", b"first");
    stage.put("b", b"second");
    let moves = [
        Move {
            from: stage.file("a"),
            to: stage.file("a.moved"),
        },
        Move {
            from: stage.file("missing"),
            to: stage.file("b.moved"),
        },
    ];
    let failure = swap::apply(&moves).unwrap_err();
    assert!(failure.not_put_back.is_empty(), "{failure:?}");
    assert_eq!(stage.names(), ["a", "b", WORKSHOP]);
    assert_eq!(stage.read("a"), b"first");
}

#[test]
fn a_rename_never_replaces_a_file_already_there() {
    let stage = Stage::new("no_replace");
    stage.put("a", b"first");
    stage.put("b", b"second");
    let moves = [Move {
        from: stage.file("a"),
        to: stage.file("b"),
    }];
    assert!(swap::apply(&moves).is_err());
    assert_eq!(stage.read("a"), b"first");
    assert_eq!(stage.read("b"), b"second");
    // The single move, without any check before it, refuses too.
    let refused = swap::move_file(&stage.file("a"), &stage.file("b")).unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(stage.read("a"), b"first");
    assert_eq!(stage.read("b"), b"second");
    swap::move_file(&stage.file("a"), &stage.file("c")).unwrap();
    assert_eq!(stage.names(), ["b", "c", WORKSHOP]);
    assert_eq!(stage.read("c"), b"first");
}

#[test]
fn files_changed_while_it_waited_stop_it_with_nothing_changed() {
    let stage = Stage::new("changed_meanwhile");
    workshop_install(&stage);
    let installer = stage.installer(&ours("build 1"));
    let outcome = swap_installer::run(&installer, &stage.environment(), &mut |question| {
        // Runvil updated itself while the question was open.
        stage.put(GATEWAY, WORKSHOPS_UPDATED);
        yes(question)
    });
    assert_eq!(
        outcome,
        Outcome::ChangedMeanwhile {
            folder: stage.install()
        }
    );
    assert!(outcome.message().contains("Nothing was changed"));
    assert_eq!(stage.read(GATEWAY), WORKSHOPS_UPDATED);
    assert_eq!(stage.names(), [GATEWAY, WORKSHOP]);
}

/// A run that stopped (a crash, a power cut) after writing the new Gateway
/// and making the first `renames` of the update case's renames, run again:
/// the swap is finished, Workshop can start its Gateway, nothing is lost.
fn crash_then_run_again(test: &str, renames: usize, backup_before: bool) {
    let stage = Stage::new(test);
    let older = WORKSHOPS;
    let current = WORKSHOPS_UPDATED;
    stage.put(GATEWAY, current);
    if backup_before {
        stage.put(BACKUP, older);
    }
    stage.put(NEW, &ours("build 1"));
    let dated = format!("{BACKUP}.2026-11-27-031500");
    let mut steps: Vec<(&str, &str)> = Vec::new();
    if backup_before {
        steps.push((BACKUP, &dated));
    }
    steps.push((GATEWAY, BACKUP));
    for (from, to) in steps.into_iter().take(renames) {
        fs::rename(stage.file(from), stage.file(to)).unwrap();
    }
    let before = stage.snapshot();
    let (outcome, _) = stage.run(&ours("build 1"), true);
    assert!(
        matches!(outcome, Outcome::Done { .. }),
        "{test}: {outcome:?}"
    );
    assert_eq!(stage.read(GATEWAY), ours("build 1"), "{test}");
    assert_eq!(stage.read(BACKUP), current, "{test}");
    assert!(!stage.file(NEW).exists(), "{test}");
    nothing_was_deleted(&before, &stage, &[]);
    if backup_before {
        assert!(
            stage.snapshot().values().any(|bytes| bytes == older),
            "{test}: the older backup was lost"
        );
    }
}

#[test]
fn a_crash_after_writing_the_new_file_is_finished_by_running_again() {
    crash_then_run_again("crash_written", 0, false);
    crash_then_run_again("crash_written_update", 0, true);
}

#[test]
fn a_crash_after_keeping_workshops_gateway_is_finished_by_running_again() {
    // The first swap: runvil-gateway.exe is gone, the backup is there.
    crash_then_run_again("crash_kept", 1, false);
}

#[test]
fn a_crash_after_keeping_the_older_backup_is_finished_by_running_again() {
    crash_then_run_again("crash_older_kept", 1, true);
    crash_then_run_again("crash_both_kept", 2, true);
}

#[test]
fn a_crash_half_way_through_one_move_is_finished_by_running_again() {
    // A move links the new name, then removes the old one: both names can
    // be left holding the same file.
    let stage = Stage::new("crash_linked");
    workshop_install(&stage);
    stage.put(BACKUP, WORKSHOPS);
    stage.put(NEW, &ours("build 1"));
    let before = stage.snapshot();
    let (outcome, _) = stage.run(&ours("build 1"), true);
    assert!(matches!(outcome, Outcome::Done { .. }), "{outcome:?}");
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
    assert_eq!(stage.read(BACKUP), WORKSHOPS);
    nothing_was_deleted(&before, &stage, &[]);
}

#[test]
fn a_half_written_new_file_is_written_again() {
    let stage = Stage::new("crash_half_written");
    workshop_install(&stage);
    let whole = ours("build 1");
    stage.put(NEW, &whole[..whole.len() / 2]);
    let (outcome, _) = stage.run(&whole, true);
    assert_eq!(
        outcome,
        Outcome::Done {
            kept_older: None,
            runvil_copy: None
        }
    );
    assert_eq!(stage.read(GATEWAY), whole);
    assert_eq!(stage.read(BACKUP), WORKSHOPS);
    assert!(!stage.file(NEW).exists());
}

#[test]
fn the_stamp_is_the_date_and_time() {
    let at = time::OffsetDateTime::from_unix_timestamp(1_795_749_300).unwrap();
    assert_eq!(swap::stamp(at), "2026-11-27-031500");
}

/// Every file that was in the stage is still there, byte for byte, under
/// some name, except those in `replaced` (earlier new Gateways, which may be
/// replaced: decision 499's "only a recognised new Gateway").
fn nothing_was_deleted(
    before: &std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>,
    stage: &Stage,
    replaced: &[Vec<u8>],
) {
    let after = stage.snapshot();
    for (path, bytes) in before {
        // The kept switcher is replaced by the new build's.
        if replaced.contains(bytes) || path.ends_with(SWITCHER) {
            continue;
        }
        assert!(
            after.values().any(|kept| kept == bytes),
            "{} was lost",
            path.display()
        );
    }
}
