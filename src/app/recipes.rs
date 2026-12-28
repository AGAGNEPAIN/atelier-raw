//! « Mes recettes » et les réglages C1–C7 de l'appareil.

use super::*;

impl App {
    pub fn save_recipe(&mut self) {
        let Some(path) = self.current_path() else { return };
        let mut r = self.settings(&path);
        r.name = self.new_name.trim().to_string();
        if r.name.is_empty() {
            return;
        }
        self.store_recipe(r);
        self.new_name.clear();
    }

    pub fn store_recipe(&mut self, r: Recipe) {
        self.library.retain(|x| x.name != r.name);
        self.library.push(r);
        self.persist_library();
    }

    pub fn persist_library(&mut self) {
        if let Err(e) = recipe::save_library(&self.library) {
            self.message = Some((tf!("Recipes not saved: {e}", "Recettes non enregistrées : {e}"), true));
        }
    }

    /// La recette de l'appareil ou de la bibliothèque qui correspond le mieux.
    pub fn shot_recipe(&self, shot: &Recipe) -> Option<ShotRecipe> {
        let all = self.slots.iter().map(|(_, r)| r).chain(&self.library);
        let (i, differences) = crate::shot::closest(shot, all)?;
        let (name, source) = match self.slots.get(i) {
            Some((slot, r)) => (r.name.clone(), format!("C{slot}")),
            None => (self.library.get(i - self.slots.len())?.name.clone(), tr("My recipes", "Mes recettes").into()),
        };
        Some(ShotRecipe { name, source, differences })
    }

    pub fn keep_slot(&mut self, n: usize) {
        if let Some((_, r)) = self.slots.iter().find(|(slot, _)| *slot as usize == n) {
            let r = r.clone();
            self.message = Some((tf!("“{}” copied to “My recipes”", "« {} » copiée dans « Mes recettes »", r.name), false));
            self.store_recipe(r);
        }
    }

    /// Enregistre si un nom est saisi, sinon va le demander.
    pub fn save_or_name_recipe(&mut self) {
        let Some(path) = self.current_path() else { return };
        if self.settings(&path).is_empty() {
            self.message = Some((tr("Change a setting first: the recipe would be empty", "Changez d'abord un réglage : la recette serait vide").into(), false));
        } else if self.new_name.trim().is_empty() {
            self.focus = false;
            self.name_recipe = true;
        } else {
            self.save_recipe();
        }
    }

    pub fn refresh_slots(&mut self) {
        let _ = self.requests.send(Request::ReadSlots);
    }

    /// La recette de « Mes recettes » appliquée à la photo affichée.
    pub fn applied_recipe(&self) -> Option<usize> {
        let settings = self.settings(&self.current_path()?);
        if settings.is_empty() {
            return None;
        }
        self.library.iter().position(|r| r.name == settings.name && r.same_look(&settings)).or_else(|| self.library.iter().position(|r| r.same_look(&settings)))
    }

    pub fn move_recipe(&mut self, i: usize, by: isize) {
        let Some(j) = i.checked_add_signed(by).filter(|&j| j < self.library.len() && i < self.library.len()) else { return };
        self.library.swap(i, j);
        self.persist_library();
    }

    pub fn start_rename(&mut self, i: usize) {
        if let Some(r) = self.library.get(i) {
            self.renaming = Some((i, r.name.clone()));
        }
    }

    /// Faux si le nom est vide ou déjà pris par une autre recette.
    pub fn can_rename(&self, i: usize, name: &str) -> bool {
        let name = name.trim();
        !name.is_empty() && !self.library.iter().enumerate().any(|(j, r)| j != i && r.name == name)
    }

    pub fn rename_recipe(&mut self, i: usize, name: &str) {
        if self.can_rename(i, name) && i < self.library.len() {
            self.library[i].name = name.trim().to_string();
            self.persist_library();
            self.renaming = None;
        }
    }

    pub fn delete_recipe(&mut self, i: usize) {
        if i < self.library.len() {
            let r = self.library.remove(i);
            self.message = Some((tf!("Recipe “{}” deleted", "Recette « {} » supprimée", r.name), false));
            self.persist_library();
        }
    }

    /// Toutes « Mes recettes », ou une seule, dans un fichier.
    pub fn export_recipes(&mut self, only: Option<usize>) {
        let list: Vec<Recipe> = match only {
            Some(i) => self.library.get(i).cloned().into_iter().collect(),
            None => self.library.clone(),
        };
        let Some(first) = list.first() else {
            self.message = Some((tr("“My recipes” is empty", "« Mes recettes » est vide").into(), false));
            return;
        };
        let name = match only {
            Some(_) => format!("{}.json", first.name.replace(['/', ':'], "-")),
            None => tr("My recipes.json", "Mes recettes.json").into(),
        };
        let Some(path) = rfd::FileDialog::new().set_title(tr("Save recipes", "Enregistrer les recettes")).set_file_name(name).add_filter(tr("Recipes", "Recettes"), &["json"]).save_file() else {
            return;
        };
        let written = serde_json::to_string_pretty(&list).map_err(|e| e.to_string()).and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string()));
        self.message = Some(match written {
            Ok(()) => (tf!("{} recipe(s) saved", "{} recette(s) enregistrée(s)", list.len()), false),
            Err(e) => (tf!("Recipes not saved: {e}", "Recettes non enregistrées : {e}"), true),
        });
    }

    pub fn import_recipes(&mut self) {
        let Some(path) = rfd::FileDialog::new().set_title(tr("Import recipes", "Importer des recettes")).add_filter(tr("Recipes", "Recettes"), &["json"]).pick_file() else { return };
        let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| recipe::parse_file(&s));
        match read {
            Ok(incoming) => {
                let found = incoming.len();
                let added = recipe::merge(&mut self.library, incoming);
                self.persist_library();
                self.message = Some((tf!("{added} recipe(s) added, {} already there", "{added} recette(s) ajoutée(s), {} déjà présente(s)", found - added), false));
            }
            Err(e) => self.message = Some((tf!("Can't import: {e}", "Import impossible : {e}"), true)),
        }
    }

    /// Ouvre le choix de l'emplacement pour envoyer une recette à l'appareil.
    pub fn open_send(&mut self, recipe: Option<usize>) {
        if self.library.is_empty() {
            self.message = Some((tr("Save a recipe to “My recipes” first", "Enregistrez d'abord une recette dans « Mes recettes »").into(), false));
            return;
        }
        let recipe = recipe.or_else(|| self.applied_recipe()).unwrap_or(0);
        self.sending = Some(SendDialog { recipe, slot: 1 });
    }

    pub fn write_slot(&mut self, send: SendDialog) {
        let Some(recipe) = self.library.get(send.recipe).cloned() else { return };
        self.write_recipe(send.slot, recipe);
    }

    pub fn write_recipe(&mut self, slot: u16, mut recipe: Recipe) {
        if self.camera.ready && self.progress.is_none() && !self.writing_slot {
            recipe.name = recipe.name.trim().to_string();
            recipe.exposure = None;
            self.writing_slot = true;
            self.sending = None;
            let _ = self.requests.send(Request::WriteSlot { slot, recipe });
        }
    }

    pub fn edit_recipe(&mut self, origin: Origin) {
        self.finish_crop(false);
        self.editor = crate::ui::open_editor(self, origin);
    }

    /// La recette appliquée à la photo affichée, sinon une neuve.
    pub fn edit_active_recipe(&mut self) {
        let origin = match self.applied_recipe() {
            Some(i) => Origin::Library(i),
            None => {
                let settings = self.current_path().map(|p| self.settings(&p)).unwrap_or_default();
                let slot = self.slots.iter().find(|(_, r)| !settings.is_empty() && r.same_look(&settings));
                slot.map_or(Origin::New, |(n, _)| Origin::Slot(*n))
            }
        };
        self.edit_recipe(origin);
    }

    /// Où enregistrer la recette de l'éditeur : à la place d'une des miennes,
    /// ou en plus (`None`). Erreur si le nom appartient à une autre.
    pub fn save_target(&self, editor: &Editor) -> Result<Option<usize>, ()> {
        let name = editor.recipe.name.trim();
        let same = self.library.iter().position(|r| r.name == name);
        match editor.origin {
            Origin::Library(i) if same.is_some_and(|j| j != i) => Err(()),
            Origin::Library(i) => Ok(Some(i).filter(|&i| i < self.library.len())),
            _ => Ok(same),
        }
    }

    pub fn save_editor(&mut self) {
        let Some(editor) = self.editor.clone() else { return };
        let mut recipe = editor.recipe.clone();
        recipe.name = recipe.name.trim().to_string();
        let Ok(target) = self.save_target(&editor) else { return };
        if recipe.name.is_empty() {
            return;
        }
        self.message = Some((tf!("“{}” saved to “My recipes”", "« {} » enregistrée dans « Mes recettes »", recipe.name), false));
        match target {
            Some(i) => self.library[i] = recipe,
            None => self.library.push(recipe),
        }
        self.persist_library();
        self.editor = None;
    }

    pub fn restore_slot(&mut self, slot: u16) {
        if self.camera.ready && self.progress.is_none() {
            self.writing_slot = true;
            self.sending = None;
            let _ = self.requests.send(Request::RestoreSlot { slot });
        }
    }

    /// L'emplacement dont la recette est appliquée à la photo affichée.
    pub fn applied_slot(&self) -> Option<u16> {
        let settings = self.settings(&self.current_path()?);
        self.slots.iter().find(|(_, r)| !settings.is_empty() && r.same_look(&settings)).map(|(n, _)| *n)
    }

    pub fn can_move_slots(&self) -> bool {
        self.camera.ready && self.progress.is_none() && !self.writing_slot && self.editor.is_none()
    }

    /// La recette de C`from` prend la place `to`, les autres se décalent.
    pub fn move_slot(&mut self, from: u16, to: u16) {
        let order = crate::camera::fuji::moved(self.slots.len() as u16, from, to);
        if !self.can_move_slots() || order.iter().copied().eq(1..=order.len() as u16) {
            return;
        }
        // Affiché tout de suite ; l'appareil est relu après l'écriture.
        self.slots = (1..).zip(&order).map(|(n, &old)| (n, self.slots[old as usize - 1].1.clone())).collect();
        self.writing_slot = true;
        self.sending = None;
        let _ = self.requests.send(Request::ReorderSlots { order });
    }
}
