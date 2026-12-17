use tauri::{AppHandle, State};
use crate::domain::model::{Phase, PlayTime, Team, Tournament};
use crate::domain::lifecycle::require_phase;
use crate::error::AppError;
use crate::events;
use crate::state::SharedState;

fn new_id() -> String {
    ulid::Ulid::new().to_string()
}

fn find_team<'a>(t: &'a mut Tournament, id: &str) -> Result<&'a mut Team, AppError> {
    t.teams.iter_mut().find(|x| x.id == id).ok_or_else(|| AppError::NotFound(format!("team {id}")))
}

#[tauri::command]
pub async fn add_team(
    name: String,
    state: State<'_, SharedState>,
    app: AppHandle,
) -> Result<Team, AppError> {
    let team = Team { id: new_id(), name, play_time: PlayTime::default() };
    let t = state.lock().unwrap().update(|t| {
        require_phase(t, &Phase::Setup, "add_team")?;
        t.teams.push(team.clone());
        Ok(())
    })?;
    events::emit_tournament_updated(&app, &t);
    Ok(team)
}

#[tauri::command]
pub async fn rename_team(
    id: String,
    name: String,
    state: State<'_, SharedState>,
    app: AppHandle,
) -> Result<(), AppError> {
    let t = state.lock().unwrap().update(|t| {
        find_team(t, &id)?.name = name;
        Ok(())
    })?;
    events::emit_tournament_updated(&app, &t);
    Ok(())
}

#[tauri::command]
pub async fn set_team_play_time(
    id: String,
    play_time: PlayTime,
    state: State<'_, SharedState>,
    app: AppHandle,
) -> Result<(), AppError> {
    let t = state.lock().unwrap().update(|t| {
        require_phase(t, &Phase::Setup, "set_team_play_time")?;
        find_team(t, &id)?.play_time = play_time;
        Ok(())
    })?;
    events::emit_tournament_updated(&app, &t);
    Ok(())
}

#[tauri::command]
pub async fn remove_team(
    id: String,
    state: State<'_, SharedState>,
    app: AppHandle,
) -> Result<(), AppError> {
    let t = state.lock().unwrap().update(|t| {
        require_phase(t, &Phase::Setup, "remove_team")?;
        find_team(t, &id)?;
        t.teams.retain(|x| x.id != id);
        Ok(())
    })?;
    events::emit_tournament_updated(&app, &t);
    Ok(())
}
