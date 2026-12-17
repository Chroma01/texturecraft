//! Choose the other texture sets that should share a layer's content.

use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, FieldLayout, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::Dialog;
use craft::ui::display::Text;
use craft::ui::form::{Field, Help};
use craft::ui::layout_components::Row;
use craft::ui::sections::{DialogRole, FooterButton};
use egui::Ui;
use serde_json::json;
use texturecraft_engine::Session;
use texturecraft_engine::core::{Layer, LayerId};

use crate::TextureCraftApp;
use crate::i18n::{tr, trf};

/// Index of the Create instances button in the dialog's `buttons` array, which `DialogOutput::picked` reports.
const CREATE: usize = 0;

#[derive(Clone, Debug, PartialEq)]
pub struct InstanceTargets {
    project: u64,
    mesh: u64,
    layer: LayerId,
    source: LayerId,
    from: usize,
    sets: Vec<(usize, String)>,
    chosen: Vec<bool>,
}

impl InstanceTargets {
    /// A set index can change meaning, and flattening an instance keeps its row ID
    /// while changing the layer that new instances would draw.
    fn current_source<'a>(&self, session: &'a Session) -> Option<&'a Layer> {
        let project = &session.doc.project;
        if !session.project_open
            || self.project != session.project_id
            || self.mesh != session.mesh_id
            || project.locate(self.layer)?.0 != self.from
            || !project.texture_sets.iter().map(|s| (s.material, &s.name)).eq(self.sets.iter().map(|(id, name)| (*id, name)))
        {
            return None;
        }

        project.content_layer(self.layer).filter(|layer| layer.id == self.source)
    }
}

pub(crate) fn open(app: &mut TextureCraftApp, layer: LayerId) {
    // A second menu request can arrive before the next frame validates the picker.
    if app.ui.windows.instance_targets.as_ref().and_then(|picker| picker.current_source(&app.session)).is_some() {
        return;
    }

    app.ui.windows.instance_targets = None;
    let project = &app.session.doc.project;
    let Some((from, _, _)) = project.locate(layer) else { return };
    let Some(source) = project.content_layer(layer) else { return };
    if project.texture_sets.len() < 2 {
        return;
    }

    app.ui.windows.instance_targets = Some(InstanceTargets {
        project: app.session.project_id,
        mesh: app.session.mesh_id,
        layer,
        source: source.id,
        from,
        sets: project.texture_sets.iter().map(|set| (set.material, set.name.clone())).collect(),
        chosen: (0..project.texture_sets.len()).map(|i| i != from).collect(),
    });
}

/// The dialog, while a layer waits for its destinations; Create instances runs `layer.instantiateSets` after the dialog ran.
pub(crate) fn show(app: &mut TextureCraftApp, ui: &mut Ui) {
    let Some(mut picker) = app.ui.windows.instance_targets.take() else { return };
    let Some(source) = picker.current_source(&app.session) else {
        if app.session.project_open && picker.project == app.session.project_id {
            app.toast(tr("The source layer or texture sets changed. Choose the destinations again."), true);
        }
        return;
    };

    let project = &app.session.doc.project;
    let layer_name = project.layers.get(&picker.layer).map(|layer| layer.name.clone()).unwrap_or_default();
    let any_chosen = picker.chosen.iter().any(|&chosen| chosen);
    let mut open = true;
    let (mut select_all, mut select_none) = (false, false);
    let output = Dialog::new(tr("Instantiate across texture sets"))
        .opened(Bind::bound(&mut open))
        .buttons([
            FooterButton::new(tr("Create instances"), DialogRole::Accept).enabled(any_chosen).disabled_reason(tr("Choose at least one texture set")),
            FooterButton::new(tr("Cancel"), DialogRole::Cancel),
        ])
        .show(ui, |ui, _| {
            let _ = Text::new(trf("Layer {name}", &[("name", &layer_name)])).show(ui);
            let _ = Row::new().show(ui, |ui, _| {
                select_all = Button::new(tr("Select all")).show(ui).clicked();
                select_none = Button::new(tr("Select none")).show(ui).clicked();
            });
            for (i, set) in project.texture_sets.iter().enumerate() {
                let name = trf("{number}. {name}", &[("number", &(i + 1)), ("name", &set.name)]);
                let Some(chosen) = picker.chosen.get_mut(i) else { continue };
                if i == picker.from {
                    let label = trf("{name} (source)", &[("name", &name)]);
                    let _ = Field::new(label).layout(FieldLayout::After).show(ui, |ui, _| {
                        let _ = Checkbox::new(Bind::given(*chosen)).enabled(false).show(ui);
                    });
                    continue;
                }
                let missing = source.channels.keys().filter(|ch| !set.has_channel(**ch)).map(|ch| tr(ch.label())).collect::<Vec<_>>();
                let mut row = Field::new(name).layout(FieldLayout::After);
                if !missing.is_empty() {
                    row = row.help(Help::Status(Tone::Warn, trf("Missing {channels}", &[("channels", &missing.join(", "))]).into()));
                }
                let _ = row.show(ui, |ui, _| {
                    let _ = Checkbox::new(Bind::bound(&mut *chosen)).show(ui);
                });
            }
        });

    if select_all {
        picker.chosen.fill(true);
        if let Some(source) = picker.chosen.get_mut(picker.from) {
            *source = false;
        }
    }
    if select_none {
        picker.chosen.fill(false);
    }

    if output.picked == Some(CREATE) {
        let sets: Vec<_> = picker.chosen.iter().enumerate().filter_map(|(i, &chosen)| chosen.then_some(i)).collect();
        if app.run("layer.instantiateSets", json!({"layer": picker.layer.0, "textureSets": sets})).is_none() {
            app.ui.windows.instance_targets = Some(picker);
        }
    } else if open && output.closed.is_none() {
        app.ui.windows.instance_targets = Some(picker);
    }
}
