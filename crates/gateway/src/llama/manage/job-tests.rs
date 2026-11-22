use super::*;

fn start(automatic: bool) -> Start<'static> {
    Start {
        operation: Operation::Install,
        requested_backend: Some("auto"),
        from_tag: None,
        automatic,
    }
}

#[test]
fn s13_26_progress_steps() {
    assert!(downloading(0, 100).abs() < f64::EPSILON);
    assert!((downloading(50, 100) - 0.45).abs() < 1e-9);
    assert!((downloading(100, 100) - 0.9).abs() < 1e-9);
    assert!((downloading(500, 100) - 0.9).abs() < 1e-9);
    assert!(downloading(5, 0).abs() < f64::EPSILON);
    assert!(downloading(99, 100) < UNPACKING);
    let steps = [downloading(1, 1), UNPACKING, TRYING, PLACING, DONE];
    assert!(steps.windows(2).all(|pair| pair[0] <= pair[1]));
    assert!((DONE - 1.0).abs() < f64::EPSILON);
}

#[test]
fn s13_26_job_idle_with_nulls_before_first_job() {
    let job = Job::default();
    let shown = serde_json::to_value(job.view()).unwrap();
    assert_eq!(
        shown,
        serde_json::json!({
            "state": "idle", "operation": null, "requested_backend": null, "message": null,
            "from_tag": null, "to_tag": null, "reload_required": null, "error": null,
            "progress": null, "phase": null, "started_at": null, "finished_at": null,
        })
    );
    assert!(!job.automatic_install_running());
    let names = [Operation::Install, Operation::Update, Operation::Switch]
        .map(|operation| serde_json::to_value(operation).unwrap());
    assert_eq!(names, ["install", "update", "switch"]);
}

#[test]
fn s13_26_one_job_at_a_time_and_its_end() {
    let job = Job::default();
    assert!(job.begin(start(true)));
    assert!(job.automatic_install_running());
    assert!(!job.begin(start(false)), "a second job while one runs");
    job.step("downloading", "downloading x.zip (1.0 MB)".to_owned(), 0.45);
    let view = job.view();
    assert_eq!(view.state, JobState::Running);
    assert_eq!(view.phase.as_deref(), Some("downloading"));
    assert_eq!(view.progress, Some(0.45));
    assert!(view.started_at.is_some());
    job.succeed("b1", false, "Installed llama.cpp b1 (cpu).".to_owned());
    let view = job.view();
    assert_eq!(view.state, JobState::Success);
    assert_eq!(view.to_tag.as_deref(), Some("b1"));
    assert_eq!(view.reload_required, Some(false));
    assert_eq!(view.progress, Some(DONE));
    assert!(view.finished_at.is_some());
    assert!(!job.automatic_install_running());
    // A later job may start; a failure keeps its reason.
    assert!(job.begin(start(false)));
    assert!(!job.automatic_install_running());
    job.fail("The install failed.", "no build");
    let view = job.view();
    assert_eq!(view.state, JobState::Error);
    assert_eq!(view.error.as_deref(), Some("no build"));
    assert_eq!(view.to_tag, None);
    // Steps after the end change nothing.
    job.step("unpacking", "unpacking".to_owned(), UNPACKING);
    assert_eq!(job.view().phase, None);
}
