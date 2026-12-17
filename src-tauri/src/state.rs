use std::path::PathBuf;
use std::sync::Mutex;
use chrono::Utc;
use crate::domain::model::Tournament;
use crate::error::AppError;
use crate::storage;

pub struct AppState {
    pub current: Option<Tournament>,
    pub current_path: Option<PathBuf>,
    pub dirty: bool,
}

impl Default for AppState {
    fn default() -> Self {
        AppState { current: None, current_path: None, dirty: false }
    }
}

impl AppState {
    /// Change the open tournament and save it. Works on a copy that only becomes current
    /// once it is on disk, so a failed change or save leaves memory matching the file.
    pub fn update(
        &mut self,
        f: impl FnOnce(&mut Tournament) -> Result<(), AppError>,
    ) -> Result<Tournament, AppError> {
        let path = self.current_path.as_ref().ok_or_else(|| AppError::Tauri("no save path".into()))?;
        let mut t = self.current.clone().ok_or(AppError::NoTournament)?;
        f(&mut t)?;
        t.updated_at = Utc::now();
        storage::save(&t, path)?;
        self.current = Some(t.clone());
        self.dirty = false;
        Ok(t)
    }
}

pub type SharedState = Mutex<AppState>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_save_leaves_tournament_unchanged() {
        let t: Tournament = serde_json::from_value(serde_json::json!({
            "schemaVersion": 1, "id": "t", "name": "Old", "createdAt": Utc::now(), "updatedAt": Utc::now(),
            "config": { "format": "swiss", "tables": [], "swissRounds": 3, "playoffTeamCount": 4,
                        "allowByes": true, "randomSeed": 0 },
            "teams": [], "phase": "setup", "rounds": [], "playoffs": null
        })).unwrap();
        let dir = std::env::temp_dir().join(format!("tm-{}", ulid::Ulid::new()));
        std::fs::create_dir(&dir).unwrap();
        let rename = |t: &mut Tournament| { t.name = "New".into(); Ok(()) };

        // Saving over a directory fails.
        let mut s = AppState { current: Some(t), current_path: Some(dir.clone()), dirty: false };
        assert!(s.update(rename).is_err());
        assert_eq!(s.current.as_ref().unwrap().name, "Old");

        let file = dir.join("t.json");
        s.current_path = Some(file.clone());
        s.update(rename).unwrap();
        assert_eq!(s.current.as_ref().unwrap().name, "New");
        assert_eq!(storage::load(&file).unwrap().name, "New");

        std::fs::remove_file(dir.with_extension("tmp")).ok();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
