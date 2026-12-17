//! After a run that did not quit normally, the app offers what it autosaved. This is a test binary of its own because
//! it points the process's data folder at a temporary one

#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use texturecraft_engine::autosave_cmds::record_origin;
use texturecraft_engine::geom::primitives;
use texturecraft_engine::session_marker::SessionMarker;
use texturecraft_engine::{Session, execute};
use texturecraft_ui_egui::TextureCraftApp;

fn project(name: &str) -> Session {
    Session::new_project(name, primitives::cube(1.0), "builtin:cube", None, 128).unwrap()
}

/// An app that has looked for interrupted runs, as the desktop app does at startup
fn start() -> Harness<'static, TextureCraftApp> {
    start_with(Session::closed().unwrap())
}

fn start_with(session: Session) -> Harness<'static, TextureCraftApp> {
    let mut harness =
        Harness::builder().with_context_setup(texturecraft_ui_egui::framework::install_headless).build_eframe(|cc| TextureCraftApp::new(cc, session));

    // The buttons are found by their English names, whatever the system's language
    harness.state_mut().ui.prefs.language = "en".into();
    harness.step();
    harness.state_mut().watch_sessions();
    harness.run_steps(3);
    harness
}

fn press(harness: &mut Harness<'_, TextureCraftApp>, name: &str) {
    harness.get_by_label(name).click();
    harness.run_steps(3);
}

/// What the live regions said over `frames` frames. The framework announces a notice once, through the window's status
/// node, which keeps the text only a moment, so a lookup after the frames finds nothing
fn listen(harness: &mut Harness<'_, TextureCraftApp>, frames: usize) -> Vec<(String, egui::accesskit::Live)> {
    let mut said = Vec::new();
    for _ in 0..frames {
        harness.step();
        said.extend(harness.root().children_recursive().filter_map(|node| {
            let live = node.accesskit_node().live();
            (live != egui::accesskit::Live::Off).then(|| node.accesskit_node().label().map(|label| (label.replace('\u{200b}', ""), live))).flatten()
        }));
    }
    said
}

/// What the live regions said until the save prompt and the project read on a worker are done, then over a few more
/// frames.
fn listen_until_settled(harness: &mut Harness<'_, TextureCraftApp>) -> Vec<(String, egui::accesskit::Live)> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut said = listen(harness, 3);
    while harness.state().ui.windows.unsaved.is_some() || harness.state().loading() {
        assert!(std::time::Instant::now() < deadline, "the save prompt or recovery did not finish");
        said.extend(listen(harness, 1));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    said.extend(listen(harness, 3));
    said
}

fn settle_recovery(harness: &mut Harness<'_, TextureCraftApp>) {
    let _ = listen_until_settled(harness);
}

fn offers(harness: &Harness<'_, TextureCraftApp>, name: &str) -> bool {
    harness.query_by_label(&format!("Recover {name}")).is_some()
}

/// The copy a run that ended unexpectedly left in `folder`
fn left_behind(folder: &Path, name: &str, run: &str) -> PathBuf {
    let copy = folder.join(format!("{name}-copy-0123456789abcdef.tcraft"));
    execute(&mut project(name), "file.saveCopy", &serde_json::json!({ "path": copy })).unwrap();
    record_origin(&copy, None, Some(run)).unwrap();
    copy
}

#[test]
fn an_interrupted_runs_copies_are_offered_until_answered() {
    let data = tempfile::tempdir().unwrap();
    texturecraft_ui_egui::set_data_root(data.path().to_path_buf());
    let folder = data.path().join("autosave");

    let crashed = SessionMarker::start(&folder).unwrap();
    let kept = left_behind(&folder, "kept", crashed.id());
    let unwanted = left_behind(&folder, "unwanted", crashed.id());
    drop(crashed);
    let quit = SessionMarker::start(&folder).unwrap();
    left_behind(&folder, "quit", quit.id());
    quit.retire().unwrap();

    let mut first = start();

    assert!(offers(&first, "kept") && offers(&first, "unwanted"));
    assert!(!offers(&first, "quit"), "a run that quit normally left nothing to recover");

    // With no widget holding the keyboard, Escape still closes the dialog, even when a shortcut binds it
    first.state_mut().ui.keymap.insert("ui.hideUi".into(), "Escape".into());
    first.run_steps(2);
    let focused = first.ctx.memory(|memory| memory.focused());
    if let Some(focused) = focused {
        first.ctx.memory_mut(|memory| memory.surrender_focus(focused));
    }

    first.run_steps(2);
    first.key_press(egui::Key::Escape);
    first.run_steps(3);

    assert!(!offers(&first, "kept"), "Escape closes the dialog");
    assert!(!craft::ui::shell::chrome_state(&first.ctx, egui::ViewportId::ROOT).chrome_hidden, "and does not run the command bound to it");
    first.state_mut().finish_session();
    drop(first);

    let mut closed = start();
    press(&mut closed, "Not now");

    assert!(!offers(&closed, "kept"));

    closed.state_mut().finish_session();
    drop(closed);

    let mut second = start();
    let focused = |name: &str| second.get_by_label(&format!("Recover {name}")).is_focused();
    assert!(focused("kept") || focused("unwanted"), "the dialog takes the keyboard");

    press(&mut second, "Discard unwanted");
    assert!(unwanted.exists(), "discarding asks first");
    assert!(second.get_by_label("Cancel").is_focused(), "the keyboard starts on the answer that keeps the copy");
    second.key_press(egui::Key::Escape);
    second.run_steps(3);

    assert!(offers(&second, "unwanted") && unwanted.exists(), "Escape keeps the copy and the dialog");
    press(&mut second, "Discard unwanted");

    // The action checks the selected copy, even if the folder can no longer be listed
    let extra_copies: Vec<_> = (0..=10_000).map(|index| folder.join(format!("other-{index}.tcraft"))).collect();
    for path in &extra_copies {
        std::fs::File::create(path).unwrap();
    }

    check_startup_listing_error(&folder, &extra_copies);
    press(&mut second, "Delete copy");
    assert!(!unwanted.exists());

    for path in extra_copies {
        std::fs::remove_file(path).unwrap();
    }

    let intact = std::fs::read(&kept).unwrap();
    std::fs::write(&kept, b"broken archive").unwrap();
    second.get_by_label("Recover kept").click();
    let said = listen_until_settled(&mut second);

    // The notice center's newest failure card: its title holds the posted text
    let failure = &craft::ui::runtime::toast::snapshot(&second.ctx)
        .into_iter()
        .rev()
        .find(|(_, card)| card.toast.tone == craft::theme::variant::Tone::Bad)
        .map(|(_, card)| card.toast.title.as_ref().unwrap_or(&card.toast.message).as_str().to_owned())
        .unwrap();
    // A failure is announced assertively: the framework's notice center gives every failure that politeness
    assert!(said.iter().any(|(text, live)| text.contains(failure.as_str()) && *live == egui::accesskit::Live::Assertive), "announce the open error");
    assert!(second.get_by_label("Recover kept").is_focused(), "return focus to the copy that failed");
    assert!(!second.state().session.project_open && kept.exists());

    second.state_mut().session.switch_to(project("work in progress"));
    second.state_mut().session.modified = true;
    press(&mut second, "Recover kept");
    second.run_steps(2);
    second.get_by_label("Don't Save").focus();
    second.run_steps(2);
    second.key_press(egui::Key::Enter);
    second.run_steps(4);
    settle_recovery(&mut second);

    assert!(second.state().ui.windows.unsaved.is_none(), "the replacement was attempted");
    assert_eq!(second.state().session.doc.project.name, "work in progress");
    assert!(second.state().session.modified, "a failed replacement must preserve unsaved changes");
    assert!(second.get_by_label("Recover kept").is_focused());

    assert!(second.state_mut().run("file.close", serde_json::json!({})).is_some());
    std::fs::write(&kept, intact).unwrap();
    second.get_by_label("Recover kept").click();

    // Both the dialog and the live notice precede the archive read
    let mut announced_before_open = false;
    for _ in 0..6 {
        second.step();
        announced_before_open |= second.query_all_by_label("Recovering kept...").count() >= 2 && second.state().session.doc.project.name != "kept";
    }

    settle_recovery(&mut second);

    assert!(announced_before_open, "the dialog said it was opening before the project was read");
    assert_eq!(second.state().session.path, None, "the recovered project is saved wherever the user chooses");
    assert_eq!(second.state().session.doc.project.name, "kept");
    assert!(kept.exists());

    second.state_mut().finish_session();
    drop(second);

    let mut third = start();

    assert!(!offers(&third, "kept"), "every copy was answered");

    third.state_mut().finish_session();
    drop(third);

    check_restarted_copy(&folder);
    check_paged_history(&folder);
    check_unrelated_archives(&folder);
    check_replaced_delete(&folder);
    check_shared_names(&folder);
    check_stale_after_prompt(&folder, false);
    check_stale_after_prompt(&folder, true);
}

fn check_restarted_copy(folder: &Path) {
    let crashed = SessionMarker::start(folder).unwrap();
    let opened = left_behind(folder, "restarted", crashed.id());
    left_behind(folder, "other", crashed.id());
    drop(crashed);

    let session = texturecraft_engine::file_cmds::open_path(opened.to_str().unwrap()).unwrap();
    let mut harness = start_with(session);

    assert!(harness.state().session.modified && harness.state().session.path.is_none());
    assert!(!offers(&harness, "restarted"), "the launcher already recovered this copy");
    assert!(offers(&harness, "other"), "the other copy still needs an answer");

    press(&mut harness, "Discard other");
    press(&mut harness, "Delete copy");
    harness.state_mut().finish_session();
    assert!(SessionMarker::claim_interrupted(folder).unwrap().is_empty());
}

fn check_paged_history(folder: &Path) {
    let crashed = SessionMarker::start(folder).unwrap();
    for index in 0..17 {
        let copy = if index == 16 {
            let renamed = folder.join("renamed.tcraft");
            execute(&mut project("renamed project"), "file.saveCopy", &serde_json::json!({ "path": renamed })).unwrap();
            renamed
        } else {
            let path = folder.join(format!("history-{index}-copy-0123456789abcdef.tcraft"));
            std::fs::File::create(&path).unwrap();
            path
        };
        let file = std::fs::File::options().write(true).open(&copy).unwrap();
        file.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(index + 1)).unwrap();
        record_origin(&copy, None, Some(crashed.id())).unwrap();
    }

    drop(crashed);

    let mut harness = start();

    assert!(offers(&harness, "renamed"));
    assert!(!offers(&harness, "history-0"));

    harness.get_by_label("Next page").focus();
    harness.run_steps(2);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);

    assert!(harness.get_by_label("Recover history-0").is_focused());
    assert!(harness.query_by_label("No known saved project").is_some());

    press(&mut harness, "Previous page");
    assert!(harness.get_by_label("Recover renamed").is_focused());

    press(&mut harness, "Next page");
    press(&mut harness, "Discard history-0");
    press(&mut harness, "Delete copy");

    assert!(offers(&harness, "renamed"));
    assert!(harness.query_by_label("Next page").is_none());
    assert!(!folder.join("history-0-copy-0123456789abcdef.tcraft").exists());

    // The keyboard went to the removed copy's place, the end of the list, and the framework scrolls the focused row into
    // view; bring the first copy back into view the way a keyboard user would before clicking it
    harness.get_by_label("Recover renamed").focus();
    harness.run_steps(2);
    press(&mut harness, "Recover renamed");
    harness.run_steps(2);
    settle_recovery(&mut harness);

    assert_eq!(harness.state().session.doc.project.name, "renamed project");
    assert!(harness.state().session.path.is_none(), "an offered copy is recovered as unsaved even after it was renamed");
    assert!(!offers(&harness, "renamed"));

    harness.state_mut().finish_session();
}

fn check_startup_listing_error(folder: &Path, copies: &[PathBuf]) {
    let crashed = SessionMarker::start(folder).unwrap();
    let marker = folder.join(format!("{}.running", crashed.id()));
    let record = serde_json::json!({"session": crashed.id()}).to_string();
    for copy in copies {
        std::fs::write(copy.with_extension("origin.json"), &record).unwrap();
    }
    drop(crashed);

    // The framework announces a notice once, through the window's status node, which keeps the text only a moment; so
    // listen to the live regions frame by frame while the app starts, as the desktop app does
    let mut harness = Harness::builder()
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, Session::closed().unwrap()));
    harness.state_mut().ui.prefs.language = "en".into();
    harness.step();
    harness.state_mut().watch_sessions();
    let said = listen(&mut harness, 6);

    // A failure is announced assertively: the framework's notice center gives every failure that politeness
    let announced = said.iter().any(|(text, live)| text.contains("Could not look for unsaved work") && *live == egui::accesskit::Live::Assertive);
    assert!(announced, "a failed listing is announced at startup");
    harness.state_mut().finish_session();
    assert!(marker.exists(), "a failed listing leaves the marker for a retry");
    for copy in copies {
        std::fs::remove_file(copy.with_extension("origin.json")).unwrap();
    }
}

fn check_unrelated_archives(folder: &Path) {
    let crashed = SessionMarker::start(folder).unwrap();
    let copy = left_behind(folder, "only interrupted copy", crashed.id());
    drop(crashed);

    for index in 0..10_000 {
        let archive = format!("other-{index}.tcraft");
        std::fs::File::create(folder.join(&archive)).unwrap();
        if index % 2 == 0 {
            std::fs::write(folder.join(&archive).with_extension("origin.json"), b"{\"session\":\"abc\",\"savedProject\":null}").unwrap();
        }
    }

    let mut harness = start();

    assert!(offers(&harness, "only interrupted copy"));
    assert!(harness.state_mut().run("project.autosaves", serde_json::json!({})).is_none(), "general listing still reports an incomplete result");

    press(&mut harness, "Discard only interrupted copy");
    press(&mut harness, "Delete copy");
    harness.state_mut().finish_session();
    assert!(!copy.exists());
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap().to_string_lossy().starts_with("other-") {
            std::fs::remove_file(path).unwrap();
        }
    }
}

fn check_replaced_delete(folder: &Path) {
    let crashed = SessionMarker::start(folder).unwrap();
    let copy = left_behind(folder, "before delete", crashed.id());
    let record = copy.with_extension("origin.json");
    let original_record = std::fs::read(&record).unwrap();
    drop(crashed);
    let mut harness = start();

    press(&mut harness, "Discard before delete");
    execute(&mut project("different archive"), "file.saveCopy", &serde_json::json!({ "path": copy })).unwrap();

    // Give the replacement a distinct version even on filesystems with coarse timestamps
    std::fs::File::options().write(true).open(&copy).unwrap().set_modified(std::time::SystemTime::UNIX_EPOCH).unwrap();
    let replacement = std::fs::read(&copy).unwrap();

    press(&mut harness, "Delete copy");

    assert_eq!(std::fs::read(&copy).expect("the replacement was not deleted"), replacement);
    assert_eq!(std::fs::read(&record).unwrap(), original_record);
    assert!(harness.get_by_label("Recover before delete").is_focused(), "focus returns to the copy whose delete failed");

    press(&mut harness, "Discard before delete");
    press(&mut harness, "Delete copy");

    assert!(!copy.exists(), "a fresh confirmation can delete the replacement");
    assert!(!record.exists(), "a fresh confirmation also removes the origin record");
    harness.state_mut().finish_session();
}

fn check_shared_names(folder: &Path) {
    let crashed = SessionMarker::start(folder).unwrap();
    let first = left_behind(folder, "Scene", crashed.id());
    let second = folder.join("Scene-copy-0123456789abcdee.tcraft");
    execute(&mut project("different scene"), "file.saveCopy", &serde_json::json!({ "path": second })).unwrap();
    record_origin(&second, None, Some(crashed.id())).unwrap();
    drop(crashed);
    let mut harness = start();

    for path in [&first, &second] {
        let copy_name = path.file_stem().unwrap().to_str().unwrap();
        for action in ["Recover", "Discard"] {
            let name = format!("{action} {copy_name}");
            let button = harness.get_by_label(&name);
            assert_eq!(button.accesskit_node().role(), egui::accesskit::Role::Button);
        }
    }

    harness.get_by_label("Discard Scene-copy-0123456789abcdee").focus();
    harness.run_steps(2);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);

    assert!(harness.query_by_label("Delete copy").is_some());
    assert!(harness.get_by_label("Cancel").is_focused());
    press(&mut harness, "Delete copy");
    assert!(first.exists() && !second.exists());
    std::fs::remove_file(first).unwrap();
    harness.state_mut().finish_session();
}

fn check_stale_after_prompt(folder: &Path, save: bool) {
    let name = if save { "after save" } else { "after discard changes" };
    let crashed = SessionMarker::start(folder).unwrap();
    let copy = left_behind(folder, name, crashed.id());
    drop(crashed);
    let mut harness = start();
    let saved = tempfile::tempdir().unwrap();
    let saved_path = saved.path().join("original.tcraft");
    harness.state_mut().session.switch_to(project("original"));
    harness.state_mut().session.path = Some(saved_path.to_str().unwrap().to_owned());
    harness.state_mut().session.modified = true;
    harness.run_steps(2);
    press(&mut harness, &format!("Recover {name}"));
    harness.run_steps(2);

    assert!(harness.state().ui.windows.unsaved.is_some(), "the recovery selection reached the save prompt");

    execute(&mut project("replacement"), "file.saveCopy", &serde_json::json!({ "path": copy })).unwrap();
    std::fs::remove_file(copy.with_extension("origin.json")).unwrap();

    harness.get_by_label(if save { "Save" } else { "Don't Save" }).click();
    let said = listen_until_settled(&mut harness);

    assert_eq!(harness.state().session.doc.project.name, "original");
    assert_eq!(harness.state().session.modified, !save);
    assert_eq!(saved_path.is_file(), save);
    assert!(harness.get_by_label(&format!("Recover {name}")).is_focused(), "keep and refocus the original recovery row");
    // A failure is announced assertively: the framework's notice center gives every failure that politeness
    assert!(said.iter().any(|(text, live)| text.contains("has changed") && *live == egui::accesskit::Live::Assertive), "the changed copy is announced");
    std::fs::remove_file(copy).unwrap();
    harness.state_mut().finish_session();
}
