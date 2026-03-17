use open_ralph_wiggum_rust::state::model::{PendingQuestion, RalphHistory, RalphState};
use open_ralph_wiggum_rust::state::store::RalphStore;
use tempfile::tempdir;

#[test]
fn store_round_trips_all_runtime_files() {
    let temp = tempdir().expect("temp dir");
    let store = RalphStore::new(temp.path());

    let state = RalphState {
        active: true,
        iteration: 4,
        prompt: "Resume the rewrite".to_string(),
        task_promise: "READY_FOR_NEXT_TASK".to_string(),
        ..RalphState::default()
    };
    let history = RalphHistory::default();
    let question = PendingQuestion {
        question: "Yes, keep going".to_string(),
        timestamp: "2026-03-17T07:45:18.155Z".to_string(),
    };

    store.save_state(&state).expect("save state");
    store.save_history(&history).expect("save history");
    store
        .save_context("# Ralph Loop Context\n\nCarry this into the next pass\n")
        .expect("save context");
    store
        .save_pending_questions(std::slice::from_ref(&question))
        .expect("save questions");

    assert_eq!(store.load_state().expect("load state"), Some(state));
    assert_eq!(store.load_history().expect("load history"), history);
    assert!(
        store
            .load_context()
            .expect("load context")
            .expect("context exists")
            .contains("Carry this into the next pass")
    );
    assert_eq!(
        store.load_pending_questions().expect("load questions"),
        vec![question]
    );
}

#[test]
fn invalid_saved_state_is_treated_as_absent() {
    let temp = tempdir().expect("temp dir");
    let store = RalphStore::new(temp.path());
    store.ensure_root_dir().expect("ensure root dir");

    std::fs::write(store.paths().state.clone(), "{not json\n").expect("seed invalid state");

    assert_eq!(store.load_state().expect("load state"), None);
}
