//! The 2D view navigates with the camera mouse bindings: Alt+left turns it (Alt+Shift snaps), Alt+right drags the zoom,
//! Ctrl+Alt+left pans 1:1, F frames the texture, and the wheel zoom stops at the reference's limits.

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use texturecraft_engine::Session;
use texturecraft_engine::geom::primitives;
use texturecraft_ui_egui::TextureCraftApp;
use texturecraft_ui_egui::state::ViewLayout;

const WINDOW: egui::Vec2 = vec2(1280.0, 800.0);

/// The app showing only the 2D view, and the rect that view fills
fn app_with(session: Session) -> (Harness<'static, TextureCraftApp>, Rect) {
    let mut harness = Harness::builder()
        .with_size(WINDOW)
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));
    harness.state_mut().session.tool.tool = texturecraft_engine::Tool::Paint;
    harness.state_mut().ui.layout = ViewLayout::Only3D;
    harness.run_steps(4);
    let view = harness.state().viewport_rect;
    harness.state_mut().ui.layout = ViewLayout::Only2D;
    harness.run_steps(4);
    (harness, view)
}

fn app() -> (Harness<'static, TextureCraftApp>, Rect) {
    app_with(texturecraft_engine::sample_session(256, 64).unwrap())
}

/// A project with two UV tiles, 1001 and 1002
fn tiled_app() -> (Harness<'static, TextureCraftApp>, Rect) {
    app_with(Session::new_project("Tiles", primitives::udim_plane(), "builtin:udim_plane", None, 128).unwrap())
}

/// Drag with `button` and `modifiers` held from `from` by `by` in a few moves
fn drag(harness: &mut Harness<'_, TextureCraftApp>, button: PointerButton, modifiers: Modifiers, from: Pos2, by: egui::Vec2) {
    harness.event(Event::ModifiersChanged(modifiers));
    harness.hover_at(from);
    harness.run_steps(2);
    harness.event(Event::PointerButton { pos: from, button, pressed: true, modifiers });
    harness.run_steps(2);
    for step in 1..=4 {
        harness.hover_at(from + by * (step as f32 / 4.0));
        harness.run_steps(1);
    }
    harness.event(Event::PointerButton { pos: from + by, button, pressed: false, modifiers });
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run_steps(3);
}

fn wheel(delta: egui::Vec2) -> Event {
    Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }
}

fn press(harness: &mut Harness<'_, TextureCraftApp>, key: Key) {
    harness.event(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
    harness.event(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
}

/// The base color tiles the selected layer has painted, as a check that a drag painted nothing
fn painted(harness: &Harness<'_, TextureCraftApp>) -> (Vec<String>, usize) {
    let session = &harness.state().session;
    let layer = session.selected_layer().expect("a selected layer");
    (session.history_labels(), session.doc.pixels.layer(layer, texturecraft_engine::core::Channel::BaseColor).map_or(0, |image| image.allocated_count()))
}

/// A point on the view clear of the corner buttons and the header
fn start(view: Rect) -> Pos2 {
    view.center() + vec2(40.0, 60.0)
}

/// The atlas size in texels
fn atlas(harness: &Harness<'_, TextureCraftApp>) -> (f64, f64) {
    let session = &harness.state().session;
    let (width, height) = session.doc.project.texture_sets[session.ts()].size();
    (width as f64, height as f64)
}

/// The atlas's width on screen in points, in an unturned view
fn atlas_screen_width(harness: &Harness<'_, TextureCraftApp>) -> f64 {
    crate::uv_view_on_screen(harness).zoom * atlas(harness).0
}

/// What a plain F gives the untiled sample: the texture's width on screen
fn fitted_width() -> f64 {
    let (mut harness, _) = app();
    press(&mut harness, Key::F);
    atlas_screen_width(&harness)
}

/// The view is unturned and `width` points wide for `texture_width` texels, centred on the texel point `centre`
fn assert_framed(harness: &Harness<'_, TextureCraftApp>, texture_width: f64, centre: [f64; 2], width: f64) {
    let view = &harness.state().ui.uv_view;
    assert!(view.rotation.abs() < 1e-6, "unturned: {}", view.rotation);
    assert!((view.center[0] - centre[0]).abs() < 1.0 && (view.center[1] - centre[1]).abs() < 1.0, "centred on {centre:?}: {:?}", view.center);
    let shown = crate::uv_view_on_screen(harness).zoom * texture_width;
    assert!((shown - width).abs() < width * 0.01, "fitted to {width}: {shown}");
}

/// A view that no frame request produced
fn disturb(harness: &mut Harness<'_, TextureCraftApp>) {
    let view = &mut harness.state_mut().ui.uv_view;
    view.zoom *= 3.0;
    view.center = [10.0, 20.0];
    view.rotation = 110.0;
    harness.run_steps(2);
}

#[test]
fn polygon_fill_draws_the_rotated_uv_bounds_between_the_drag_corners() {
    let (mut harness, view) = tiled_app();
    harness.state_mut().session.tool.tool = texturecraft_engine::Tool::PolygonFill;
    harness.state_mut().ui.uv_view.rotation = 35.0;
    let origin = view.center() - vec2(50.0, 40.0);
    let opposite = view.center() + vec2(70.0, 20.0);
    harness.hover_at(origin);
    harness.run_steps(2);
    harness.event(Event::PointerButton { pos: origin, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    harness.step();

    harness.hover_at(opposite);
    harness.run_steps(2);

    let near = |points: &[Pos2], endpoint: Pos2| points.iter().any(|point| point.distance(endpoint) < 0.5);
    let points = harness
        .output()
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Path(path) if path.closed && near(&path.points, origin) && near(&path.points, opposite) => Some(&path.points),
            _ => None,
        })
        .expect("the fill preview draws a closed path through both drag corners");
    let edge = points[1] - points[0];
    assert!(edge.x.abs() > 1.0 && edge.y.abs() > 1.0, "the box is turned with the view: {edge:?}");
}

#[test]
fn alt_left_drag_turns_the_view_and_does_not_pan_or_paint() {
    let (mut harness, view) = app();
    let before = harness.state().ui.uv_view;
    let marks = painted(&harness);
    assert_eq!(before.rotation, 0.0);

    drag(&mut harness, PointerButton::Primary, Modifiers::ALT, start(view), vec2(80.0, 10.0));

    let after = harness.state().ui.uv_view;
    assert!(after.rotation != 0.0, "the view turned");
    assert_eq!((after.center, after.zoom, painted(&harness)), (before.center, before.zoom, marks), "no pan, no zoom, no paint");
}

#[test]
fn alt_shift_left_drag_turns_in_quarter_steps() {
    let (mut harness, view) = app();

    // A 300 x 200 point drag is a half turn
    drag(&mut harness, PointerButton::Primary, Modifiers::ALT | Modifiers::SHIFT, start(view), vec2(300.0, 200.0));
    let half = harness.state().ui.uv_view.rotation.rem_euclid(360.0);
    assert!((half - 180.0).abs() < 1.0, "{half}");
    harness.state_mut().ui.uv_view.rotation = 0.0;
    for by in [vec2(300.0, 200.0), vec2(-90.0, 0.0), vec2(40.0, 0.0)] {
        drag(&mut harness, PointerButton::Primary, Modifiers::ALT | Modifiers::SHIFT, start(view), by);
        let steps = harness.state().ui.uv_view.rotation / 90.0;
        assert!((steps - steps.round()).abs() < 1e-3, "{by:?}: {steps} quarter turns");
    }
}

#[test]
fn alt_right_drag_zooms_in_to_the_right_and_out_upwards() {
    let (mut harness, view) = app();
    let start_zoom = harness.state().ui.uv_view.zoom;
    drag(&mut harness, PointerButton::Secondary, Modifiers::ALT, start(view), vec2(100.0, 0.0));
    let zoomed_in = harness.state().ui.uv_view.zoom;
    assert!(zoomed_in > start_zoom, "right zooms in: {start_zoom} -> {zoomed_in}");
    assert!(!harness.state().properties_popup.open, "no context menu");

    harness.state_mut().ui.uv_view.zoom = start_zoom;
    drag(&mut harness, PointerButton::Secondary, Modifiers::ALT, start(view), vec2(0.0, -100.0));
    let zoomed_out = harness.state().ui.uv_view.zoom;
    assert!(zoomed_out < start_zoom, "up zooms out: {start_zoom} -> {zoomed_out}");
}

#[test]
fn ctrl_alt_left_pans_one_to_one() {
    // A real Ctrl press sets both `ctrl` and `command`
    let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
    let cases = [
        (PointerButton::Primary, Modifiers::MAC_CMD | Modifiers::COMMAND | Modifiers::ALT),
        (PointerButton::Middle, Modifiers::ALT),
        (PointerButton::Primary, Modifiers::ALT | ctrl),
        (PointerButton::Middle, Modifiers::NONE),
    ];
    for (button, modifiers) in cases {
        let (mut harness, view) = app();
        let marks = painted(&harness);
        let brush = harness.state().session.tool.brush.clone();
        let before = harness.state().ui.uv_view;
        let points_per_texel = crate::uv_view_on_screen(&harness).zoom;
        drag(&mut harness, button, modifiers, start(view), vec2(100.0, -40.0));
        assert_eq!(harness.state().session.tool.brush, brush, "{modifiers:?}: the brush is left alone");
        let after = harness.state().ui.uv_view;

        // The document follows the pointer, so the centre moves the other way
        let moved = vec2(-(after.center[0] - before.center[0]) as f32, -(after.center[1] - before.center[1]) as f32) * points_per_texel as f32;
        assert!((moved - vec2(100.0, -40.0)).length() < 1.5, "{modifiers:?}: moved {moved:?}");
        assert_eq!((after.rotation, after.zoom, painted(&harness)), (before.rotation, before.zoom, marks), "{modifiers:?}: only a pan");
    }
}

#[test]
fn the_wheel_stops_at_the_reference_zoom_limits() {
    let (mut harness, view) = app();
    press(&mut harness, Key::F);
    let fitted = atlas_screen_width(&harness);
    let fitted_zoom = harness.state().ui.uv_view.zoom;
    harness.hover_at(view.center());
    harness.run_steps(2);

    // Each direction starts just inside its limit, so the wheel reaches it in a few notches
    for (scroll, limit, inside) in [(400.0, texturecraft_render::UV_VIEW_MAX_ZOOM as f64, 0.9), (-400.0, texturecraft_render::UV_VIEW_MIN_ZOOM as f64, 1.1)] {
        harness.state_mut().ui.uv_view.zoom = fitted_zoom * limit * inside;
        harness.run_steps(2);
        let mut zoom = harness.state().ui.uv_view.zoom;
        for _ in 0..200 {
            harness.event(wheel(vec2(0.0, scroll)));
            harness.run_steps(3);
            let now = harness.state().ui.uv_view.zoom;
            if now == zoom {
                break;
            }
            zoom = now;
        }
        harness.run_steps(10);
        let ratio = atlas_screen_width(&harness) / fitted;
        assert!((ratio - limit).abs() < limit * 0.01, "stops at {limit} of the fitted width: {ratio}");
    }
}

/// The screen rect of the view whose canvas is named `name` ("3D view" or "2D view")
fn view_rect(h: &Harness<'_, TextureCraftApp>, name: &str) -> Rect {
    h.get_by_role_and_label(Role::Canvas, name).rect()
}

/// Whether the 2D view was framed since [`disturb`] turned it: a frame resets the turn
fn uv_framed(h: &Harness<'_, TextureCraftApp>) -> bool {
    h.state().ui.uv_view.rotation.abs() < 1e-6
}

#[test]
fn frame_shortcut_preserves_the_other_view_and_the_menu_frames_both() {
    let (mut h, _) = app();
    h.state_mut().ui.layout = ViewLayout::Split;
    for swapped in [false, true] {
        h.state_mut().ui.swap_views = swapped;
        h.run_steps(4);
        let model = view_rect(&h, "3D view");
        let uv = view_rect(&h, "2D view");
        let panel = egui::pos2(WINDOW.x - 40.0, model.center().y);
        assert!(!model.contains(panel) && !uv.contains(panel));
        for (at, menu, frame_model, frame_uv) in
            [(panel, false, true, true), (model.center(), true, true, true), (model.center(), false, true, false), (uv.center(), false, false, true)]
        {
            h.state_mut().session.camera.distance = 42.0;
            disturb(&mut h);
            h.hover_at(at);
            h.run_steps(2);
            if menu {
                let ctx = h.ctx.clone();
                texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "viewport.frame");
                h.run_steps(2);
            } else {
                press(&mut h, Key::F);
            }
            assert_eq!(h.state().session.camera.distance != 42.0, frame_model, "3D at {at:?}");
            assert_eq!(uv_framed(&h), frame_uv, "2D at {at:?}");
        }
    }
}

/// Opens the in-place rename of the selected layer by a double click on its name in the Layers panel; the layer's name
fn start_rename(h: &mut Harness<'_, TextureCraftApp>) -> String {
    let session = &h.state().session;
    let layer = session.selected_layer().expect("a selected layer");
    let name = session.doc.project.layers.get(&layer).expect("the selected layer").name.clone();
    let row = super::layer_row(h, &name).rect();
    let at = h
        .query_all_by(|n| n.role() == Role::Cell && n.label().as_deref() == Some(name.as_str()))
        .map(|n| n.rect())
        .filter(|cell| row.contains(cell.center()))
        // The thumbnail's cell carries the row's name too; the name column is the wider
        .max_by(|a, b| a.width().total_cmp(&b.width()))
        .expect("the row shows its name in the name column")
        .center();
    super::double_click_at(h, at);
    h.run_steps(3);
    name
}

/// Whether the rename editor shows `text`
fn renaming(h: &Harness<'_, TextureCraftApp>, text: &str) -> bool {
    h.query_all_by(|n| n.role() == Role::TextInput && !n.is_hidden() && n.value().as_deref() == Some(text)).next().is_some()
}

#[test]
fn frame_click_uses_each_pressed_canvas_even_after_editing() {
    let (mut h, _) = app();
    h.state_mut().ui.layout = ViewLayout::Split;
    h.state_mut().ui.keymap.insert("viewport.frame".into(), "Shift+LMB".into());
    h.run_steps(4);
    let uv = view_rect(&h, "2D view").center();
    let model = view_rect(&h, "3D view").center();
    let click = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::SHIFT };

    h.state_mut().session.camera.distance = 42.0;
    disturb(&mut h);
    h.input_mut().events.extend([click(model, true), click(model, false), Event::PointerMoved(uv)]);
    h.run_steps(3);
    assert_ne!(h.state().session.camera.distance, 42.0);
    assert!(!uv_framed(&h));

    let name = start_rename(&mut h);
    assert!(renaming(&h, &name), "the rename editor is open");
    h.state_mut().session.camera.distance = 42.0;

    h.input_mut().events.extend([click(uv, true), click(uv, false), Event::PointerMoved(model)]);
    h.run_steps(4);
    assert!(!renaming(&h, &name), "the click ends the edit");
    assert_eq!(h.state().session.camera.distance, 42.0);
    assert!(uv_framed(&h));

    disturb(&mut h);
    h.input_mut().events.extend([click(uv, true), click(uv, false), click(model, true), click(model, false)]);
    h.run_steps(3);
    assert_ne!(h.state().session.camera.distance, 42.0);
    assert!(uv_framed(&h));
}

fn switch_then_frame(h: &mut Harness<'_, TextureCraftApp>, switch: Key) {
    let key = |key, pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([key(switch, true), key(switch, false), key(Key::F, true), key(Key::F, false)]);
    h.run_steps(3);
}

#[test]
fn frame_after_switching_layouts_uses_the_remaining_canvas() {
    let (mut h, _) = app();
    for (switch, hovered, expected) in [(Key::F2, "2D view", ViewLayout::Only3D), (Key::F3, "3D view", ViewLayout::Only2D)] {
        h.state_mut().ui.layout = ViewLayout::Split;
        h.run_steps(4);
        let point = view_rect(&h, hovered).center();
        h.hover_at(point);
        h.run_steps(2);
        h.state_mut().session.camera.distance = 42.0;
        disturb(&mut h);

        switch_then_frame(&mut h, switch);
        assert_eq!(h.state().ui.layout, expected);
        press(&mut h, Key::F1);
        assert_eq!(h.state().session.camera.distance != 42.0, expected == ViewLayout::Only3D);
        assert_eq!(uv_framed(&h), expected == ViewLayout::Only2D);
    }
}

#[test]
fn frame_after_switching_modes_ignores_the_previous_uv_canvas() {
    use texturecraft_ui_egui::state::Mode;

    let (mut h, _) = app();
    let uv = view_rect(&h, "2D view").center();
    h.hover_at(uv);
    h.run_steps(2);
    h.state_mut().session.camera.distance = 42.0;
    disturb(&mut h);

    switch_then_frame(&mut h, Key::F10);
    assert_eq!(h.state().ui.mode, Mode::Rendering);
    assert_ne!(h.state().session.camera.distance, 42.0);

    press(&mut h, Key::F9);
    assert_eq!(h.state().ui.mode, Mode::Painting);
    assert!(!uv_framed(&h));
}

#[test]
fn f_frames_the_texture_and_resets_the_turn() {
    let reference = fitted_width();
    let (mut harness, _) = app();
    disturb(&mut harness);
    press(&mut harness, Key::F);
    let (width, height) = atlas(&harness);
    assert_framed(&harness, width, [width / 2.0, height / 2.0], reference);
}

#[test]
fn f_frames_tile_1001_in_a_uv_tile_project() {
    let reference = fitted_width();
    let (mut harness, _) = tiled_app();
    disturb(&mut harness);
    press(&mut harness, Key::F);

    // Two tiles side by side: tile 1001 is the left half of the atlas
    let (width, height) = atlas(&harness);
    assert_framed(&harness, width / 2.0, [width / 4.0, height / 2.0], reference);
}

#[test]
fn double_click_still_resets_the_view_and_the_rotation() {
    let reference = fitted_width();
    let (mut harness, view) = app();
    disturb(&mut harness);
    let at = start(view);
    harness.hover_at(at);
    harness.run_steps(2);

    // Both clicks in one frame, inside egui's double-click time
    for _ in 0..2 {
        harness.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        harness.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    }
    harness.run_steps(2);
    let (width, height) = atlas(&harness);
    assert_framed(&harness, width, [width / 2.0, height / 2.0], reference);
}

#[test]
fn painting_follows_the_turned_view() {
    let (mut harness, view) = app();
    harness.state_mut().ui.uv_view.rotation = 90.0;
    harness.run_steps(2);
    let before = painted(&harness).1;
    drag(&mut harness, PointerButton::Primary, Modifiers::NONE, view.center(), vec2(30.0, 0.0));
    assert!(painted(&harness).1 > before, "a stroke on the turned texture still paints");
}

#[test]
fn brush_toggles_preserve_the_chosen_symmetry_axes() {
    let (mut harness, _) = app();
    harness.state_mut().session.tool.brush.symmetry.y = true;
    harness.state_mut().session.tool.brush.symmetry.enabled = false;
    press(&mut harness, Key::L);
    assert!(harness.state().session.tool.brush.symmetry.any());
    press(&mut harness, Key::L);
    let symmetry = harness.state().session.tool.brush.symmetry;
    assert!(!symmetry.any() && symmetry.y);
    press(&mut harness, Key::D);
    assert!(harness.state().session.tool.brush.lazy > 0.0);
    press(&mut harness, Key::D);
    assert_eq!(harness.state().session.tool.brush.lazy, 0.0);
}

#[test]
fn ctrl_alt_can_start_panning_during_a_primary_tool_drag_in_either_view() {
    for layout in [ViewLayout::Only2D, ViewLayout::Only3D] {
        let (mut h, view) = app();
        h.state_mut().ui.layout = layout;
        h.run_steps(4);
        let pos = start(view);
        let button = PointerButton::Primary;
        h.hover_at(pos);
        h.run_steps(2);
        h.event(Event::PointerButton { pos, button, pressed: true, modifiers: Modifiers::NONE });
        h.run_steps(2);
        h.hover_at(pos + vec2(12.0, 0.0));
        h.run_steps(2);
        let camera = h.state().session.camera;
        let centre = h.state().ui.uv_view.center;
        let modifiers = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::ALT;
        h.event(Event::ModifiersChanged(modifiers));
        h.run_steps(2);
        let end = pos + vec2(80.0, 30.0);
        h.hover_at(end);
        h.run_steps(2);
        h.event(Event::PointerButton { pos: end, button, pressed: false, modifiers });
        h.run_steps(2);
        if layout == ViewLayout::Only2D {
            assert_ne!(h.state().ui.uv_view.center, centre);
        } else {
            assert_ne!(h.state().session.camera.target, camera.target);
            assert_eq!(h.state().session.camera.yaw, camera.yaw);
        }
    }
}

#[test]
fn ctrl_alt_left_pans_the_3d_camera_and_neither_orbits_it_nor_adjusts_the_brush() {
    let (mut harness, _) = app();
    harness.state_mut().ui.layout = ViewLayout::Only3D;
    harness.run_steps(4);
    let view = harness.state().viewport_rect;
    let (camera, brush) = (harness.state().session.camera, harness.state().session.tool.brush.clone());

    for modifier in [Modifiers::CTRL, Modifiers::MAC_CMD] {
        let before = harness.state().session.camera;
        drag(&mut harness, PointerButton::Primary, Modifiers::ALT | Modifiers::COMMAND | modifier, start(view), vec2(80.0, 30.0));
        assert_ne!(harness.state().session.camera.target, before.target);
    }

    let after = harness.state().session.camera;
    assert!(after.target != camera.target, "the camera panned");
    assert_eq!((after.yaw, after.pitch, after.distance), (camera.yaw, camera.pitch, camera.distance), "no orbit, no zoom");
    assert_eq!(harness.state().session.tool.brush, brush, "the brush is left alone");
}

#[test]
fn f_in_baking_mode_resets_the_2d_view_that_baking_draws() {
    let reference = fitted_width();
    let (mut harness, _) = app();
    disturb(&mut harness);
    harness.state_mut().ui.mode = texturecraft_ui_egui::state::Mode::Baking;
    harness.run_steps(3);
    press(&mut harness, Key::F);
    harness.state_mut().ui.mode = texturecraft_ui_egui::state::Mode::Painting;
    harness.run_steps(4);
    let (width, height) = atlas(&harness);
    assert_framed(&harness, width, [width / 2.0, height / 2.0], reference);
}

#[test]
fn on_mac_middle_drag_zooms_instead_of_panning() {
    let (mut harness, view) = app();
    harness.ctx.set_os(egui::os::OperatingSystem::Mac);
    let before = painted(&harness);
    let (zoom, centre) = (harness.state().ui.uv_view.zoom, harness.state().ui.uv_view.center);
    drag(&mut harness, PointerButton::Middle, Modifiers::NONE, start(view), egui::vec2(35.0, 20.0));
    let ui = &harness.state().ui;
    assert_ne!(ui.uv_view.zoom, zoom);
    assert_eq!((ui.uv_view.center, painted(&harness)), (centre, before));
}

#[test]
fn a_rebound_rotation_does_not_paint_or_change_the_brush() {
    let (mut harness, view) = app();
    harness.state_mut().ui.keymap.insert("mouse.rotate".into(), "Alt+Shift+MMB".into());
    let before = painted(&harness);
    let brush = harness.state().session.tool.brush.clone();

    drag(&mut harness, PointerButton::Middle, Modifiers::ALT | Modifiers::SHIFT, start(view), vec2(80.0, 0.0));

    assert_ne!(harness.state().ui.uv_view.rotation, 0.0);
    assert_eq!(painted(&harness), before);
    assert_eq!(harness.state().session.tool.brush, brush);
}

#[test]
fn swapping_tool_and_menu_buttons_moves_the_tool_in_the_view() {
    let (mut harness, view) = app();
    let before = painted(&harness);
    harness.state_mut().ui.keymap.insert("mouse.tool".into(), "RMB".into());
    harness.run_steps(2);
    drag(&mut harness, PointerButton::Secondary, Modifiers::NONE, start(view), vec2(35.0, 16.0));
    assert_ne!(painted(&harness), before);
}

#[test]
fn a_saved_plain_click_command_cannot_take_painting_away() {
    let (mut harness, view) = app();
    let before = painted(&harness);
    harness.state_mut().ui.keymap.insert("mouse.tool".into(), String::new());
    harness.state_mut().ui.keymap.insert("ui.hideUi".into(), "LMB".into());
    harness.run_steps(2);

    drag(&mut harness, PointerButton::Primary, Modifiers::NONE, start(view), vec2(35.0, 16.0));

    assert!(!craft::ui::shell::chrome_state(&harness.ctx, egui::ViewportId::ROOT).chrome_hidden);
    assert_ne!(painted(&harness), before);
}
