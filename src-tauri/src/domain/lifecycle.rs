use crate::domain::model::{Match, MatchStatus, Phase, Tournament};
use crate::error::AppError;

/// Cups per rack at the start of a game.
pub const MAX_CUPS: u32 = 10;

/// True when a schedule exists and every group match is completed (or a bye).
pub fn group_is_complete(t: &Tournament) -> bool {
    !t.rounds.is_empty() && t.rounds.iter().all(|r| r.matches.iter().all(|m| m.is_terminal()))
}

/// Is another group match currently being played on this table?
pub fn table_in_use(t: &Tournament, table_id: &str) -> bool {
    t.rounds.iter().flat_map(|r| &r.matches)
        .any(|m| m.status == MatchStatus::InProgress && m.table_id.as_deref() == Some(table_id))
}

pub fn require_valid_cups(cups_a: u32, cups_b: u32) -> Result<(), AppError> {
    if cups_a > MAX_CUPS || cups_b > MAX_CUPS {
        return Err(AppError::InvalidArgument(format!("A rack has at most {MAX_CUPS} cups")));
    }
    Ok(())
}

pub fn require_phase(t: &Tournament, phase: &Phase, op: &str) -> Result<(), AppError> {
    if &t.phase != phase {
        Err(AppError::WrongPhase(format!(
            "{op} requires phase {phase:?}, current is {:?}",
            t.phase
        )))
    } else {
        Ok(())
    }
}

/// Find a match by ID across all group rounds, returning mutable ref.
pub fn find_group_match<'a>(t: &'a mut Tournament, match_id: &str) -> Result<&'a mut Match, AppError> {
    for round in &mut t.rounds {
        if let Some(m) = round.matches.iter_mut().find(|m| m.id == match_id) {
            return Ok(m);
        }
    }
    Err(AppError::NotFound(format!("match {match_id}")))
}

/// Find a match by ID in either group rounds or playoffs.
pub fn find_any_match<'a>(t: &'a mut Tournament, match_id: &str) -> Result<&'a mut Match, AppError> {
    for round in &mut t.rounds {
        if let Some(m) = round.matches.iter_mut().find(|m| m.id == match_id) {
            return Ok(m);
        }
    }
    if let Some(playoffs) = t.playoffs.as_mut() {
        if let Some(m) = playoffs.third_place_match.as_mut().filter(|m| m.id == match_id) {
            return Ok(m);
        }
        if let Some(m) = playoffs.matches.iter_mut().find(|m| m.id == match_id) {
            return Ok(m);
        }
    }
    Err(AppError::NotFound(format!("match {match_id}")))
}

/// Find a match by ID in playoffs matches.
pub fn find_playoff_match<'a>(t: &'a mut Tournament, match_id: &str) -> Result<&'a mut Match, AppError> {
    let playoffs = t
        .playoffs
        .as_mut()
        .ok_or_else(|| AppError::NotFound("playoffs".into()))?;

    if let Some(m) = playoffs.third_place_match.as_mut().filter(|m| m.id == match_id) {
        return Ok(m);
    }
    playoffs
        .matches
        .iter_mut()
        .find(|m| m.id == match_id)
        .ok_or_else(|| AppError::NotFound(format!("playoff match {match_id}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cups_are_limited_to_one_rack() {
        assert!(require_valid_cups(0, 0).is_ok()); // both racks cleared in the same turn
        assert!(require_valid_cups(10, 0).is_ok());
        assert!(require_valid_cups(11, 0).is_err());
        assert!(require_valid_cups(0, 999).is_err());
    }
}
