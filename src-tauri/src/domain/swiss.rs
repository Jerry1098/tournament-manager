use std::collections::{HashMap, HashSet};
use chrono::Utc;
use rand::seq::SliceRandom;
use rand_chacha::ChaCha8Rng;
use rand::{Rng, SeedableRng};

use crate::domain::model::{BYE, Match, MatchStatus, Phase, PlayTime, Round, TableConfig, Tournament};

fn new_id() -> String {
    ulid::Ulid::new().to_string()
}

fn make_match(round_index: u32, a: &str, b: &str, table_id: Option<String>) -> Match {
    Match {
        id: new_id(),
        round_index: round_index as i32,
        team_a: a.to_string(),
        team_b: b.to_string(),
        cups_a: 0,
        cups_b: 0,
        status: if b == BYE { MatchStatus::Bye } else { MatchStatus::Scheduled },
        table_id,
        started_at: None,
        completed_at: None,
        time_limit_seconds: None,
        paused_at: None,
        paused_elapsed_seconds: 0,
    }
}

/// Per-team target games per category for a team that plays `total_games` non-bye matches.
/// Uses the largest-remainder method so that `sum(targets) == total_games`.
pub fn calculate_category_targets(total_games: u32, tables: &[TableConfig]) -> HashMap<String, u32> {
    if tables.is_empty() { return HashMap::new(); }

    let mut cat_counts: HashMap<String, u32> = HashMap::new();
    for t in tables {
        *cat_counts.entry(t.category.clone()).or_default() += 1;
    }

    let total_tables = tables.len() as f64;

    // Exact proportional quota per category (sorted for determinism)
    let mut entries: Vec<(String, f64)> = cat_counts.iter()
        .map(|(cat, &cnt)| (cat.clone(), total_games as f64 * cnt as f64 / total_tables))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    // Floor allocations
    let mut result: HashMap<String, u32> = entries.iter()
        .map(|(cat, val)| (cat.clone(), val.floor() as u32))
        .collect();

    let sum_floors: u32 = result.values().sum();
    let to_distribute = total_games.saturating_sub(sum_floors);

    // Distribute remainder by largest fractional parts (deterministic tie-break by name)
    let mut by_remainder: Vec<(String, f64)> = entries.iter()
        .map(|(cat, val)| (cat.clone(), val - val.floor()))
        .collect();
    by_remainder.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });

    for i in 0..to_distribute as usize {
        if i < by_remainder.len() {
            *result.entry(by_remainder[i].0.clone()).or_default() += 1;
        }
    }

    result
}

/// Generate all group-phase pairings so that every team gets exactly `games` results.
///
/// No pairing repeats until every team has met every other team. Byes are only used
/// when both the team count and `games` are odd (the total can't be split into pairs
/// then): exactly one team gets a single bye, `bye_team` if given, else a random one.
fn generate_pairings(team_ids: &[String], games: u32, bye_team: Option<&String>, rng: &mut ChaCha8Rng) -> Vec<(String, String)> {
    let n = team_ids.len();
    if n < 2 { return Vec::new(); }

    let mut ids: Vec<&String> = team_ids.iter().collect();
    ids.shuffle(rng);
    // The last seat is the one that gets the bye.
    if let Some(i) = ids.iter().position(|id| Some(*id) == bye_team) { ids.swap(i, n - 1); }

    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut bye: Option<usize> = None;
    let mut left = games as usize;

    while left > 0 {
        // One full round-robin is n-1 games per team; repeat only if more are requested.
        let take = left.min(n - 1);
        left -= take;

        if n % 2 == 0 {
            // Circle method: n-1 disjoint perfect matchings, pick `take` of them.
            let mut passes: Vec<usize> = (0..n - 1).collect();
            passes.shuffle(rng);
            for &p in &passes[..take] {
                pairs.push((p, n - 1));
                for k in 1..n / 2 {
                    pairs.push(((p + k) % (n - 1), (p + n - 1 - k) % (n - 1)));
                }
            }
        } else {
            // Teams on a circle: pairing everyone with the team `d` seats away gives
            // each team 2 games, and different distances never share a pairing.
            let mut distances: Vec<usize> = (1..=n / 2).collect();
            if take % 2 == 1 {
                // Odd game: pair neighbours (distance 1); the last seat is left over.
                distances.remove(0);
                pairs.extend((0..n / 2).map(|k| (2 * k, 2 * k + 1)));
                bye = Some(n - 1);
            }
            distances.shuffle(rng);
            for &d in &distances[..take / 2] {
                pairs.extend((0..n).map(|i| (i, (i + d) % n)));
            }
        }
    }

    let mut out: Vec<(String, String)> = pairs.into_iter()
        .map(|(a, b)| (ids[a].clone(), ids[b].clone()))
        .collect();
    if let Some(i) = bye {
        out.push((ids[i].clone(), BYE.to_string()));
    }
    out
}

/// Assign a table category to every non-bye match.
///
/// `slack` None: every team hits its proportional target exactly, so teams with the
/// same number of games play the same category mix. Some(s): each team's count may be
/// its proportional share rounded down or up, plus or minus `s` further games.
///
/// Min-conflicts local search: start random, then repeatedly take a team outside its
/// limits and move one of its matches to the category that reduces the violation most.
/// Returns None if no valid assignment was found.
fn try_assign_categories(
    all_pairs: &[(String, String)],
    tables: &[TableConfig],
    slack: Option<i32>,
    rng: &mut ChaCha8Rng,
) -> Option<Vec<Option<String>>> {
    let mut cats: Vec<String> = tables.iter().map(|t| t.category.clone()).collect();
    cats.sort();
    cats.dedup();
    let k = cats.len();
    if k == 0 { return Some(vec![None; all_pairs.len()]); }

    // Index teams and collect each team's matches
    let mut team_idx: HashMap<&str, usize> = HashMap::new();
    let mut team_matches: Vec<Vec<usize>> = Vec::new();
    let mut ends: Vec<Option<(usize, usize)>> = Vec::with_capacity(all_pairs.len());
    for (mi, (a, b)) in all_pairs.iter().enumerate() {
        if b == BYE { ends.push(None); continue; }
        let mut idx = |id| {
            let next = team_matches.len();
            let i = *team_idx.entry(id).or_insert(next);
            if i == next { team_matches.push(Vec::new()); }
            team_matches[i].push(mi);
            i
        };
        ends.push(Some((idx(a.as_str()), idx(b.as_str()))));
    }

    // Allowed games per team and category, as (min, max)
    let limits: Vec<Vec<(i32, i32)>> = team_matches.iter().map(|ms| {
        let targets = calculate_category_targets(ms.len() as u32, tables);
        cats.iter().map(|c| {
            let Some(slack) = slack else { return (targets[c] as i32, targets[c] as i32) };
            let share = ms.len() * tables.iter().filter(|t| &t.category == c).count();
            ((share / tables.len()) as i32 - slack, share.div_ceil(tables.len()) as i32 + slack)
        }).collect()
    }).collect();

    // Every match uses up two team slots, so if all teams have a fixed count for a
    // category, an odd total can never work.
    if (0..k).any(|c| {
        limits.iter().all(|l| l[c].0 == l[c].1) && limits.iter().map(|l| l[c].0).sum::<i32>() % 2 != 0
    }) {
        return None;
    }

    let mut assigned: Vec<usize> = ends.iter().map(|_| rng.gen_range(0..k)).collect();
    let mut counts = vec![vec![0i32; k]; team_matches.len()];
    for (mi, e) in ends.iter().enumerate() {
        if let Some((a, b)) = *e {
            counts[a][assigned[mi]] += 1;
            counts[b][assigned[mi]] += 1;
        }
    }
    let off = |v: i32, (lo, hi): (i32, i32)| (lo - v).max(v - hi).max(0);

    // ponytail: capped local search; raise the budget if large fields fail to balance
    for _ in 0..all_pairs.len() * 100 {
        let bad: Vec<usize> = (0..counts.len())
            .filter(|&t| (0..k).any(|c| off(counts[t][c], limits[t][c]) > 0))
            .collect();
        let Some(&team) = bad.choose(rng) else {
            return Some(ends.iter().zip(&assigned)
                .map(|(e, &c)| e.map(|_| cats[c].clone()))
                .collect());
        };

        // Best move among this team's matches; random tie-breaks, plus an occasional
        // random move to escape dead ends.
        let mut moves: Vec<(i32, usize, usize)> = Vec::new();
        for &mi in &team_matches[team] {
            let (a, b) = ends[mi].unwrap();
            let from = assigned[mi];
            for to in (0..k).filter(|&c| c != from) {
                let delta: i32 = [a, b].iter().map(|&t| {
                    off(counts[t][from] - 1, limits[t][from]) - off(counts[t][from], limits[t][from])
                        + off(counts[t][to] + 1, limits[t][to]) - off(counts[t][to], limits[t][to])
                }).sum();
                moves.push((delta, mi, to));
            }
        }
        if !rng.gen_bool(0.05) {
            let best = moves.iter().map(|m| m.0).min()?;
            moves.retain(|m| m.0 == best);
        }
        let &(_, mi, to) = moves.choose(rng)?;
        let (a, b) = ends[mi].unwrap();
        for t in [a, b] {
            counts[t][assigned[mi]] -= 1;
            counts[t][to] += 1;
        }
        assigned[mi] = to;
    }
    None
}

/// Batch pairs (with pre-assigned categories) into scheduling rounds.
/// Each round uses at most one instance of each physical table.
/// No team appears twice in a round.
fn batch_into_rounds(
    all_pairs: &[(String, String)],
    assignments: &[Option<String>],
    tables: &[TableConfig],
) -> Vec<Round> {
    let mut pending: Vec<(String, String, Option<String>)> = all_pairs.iter().zip(assignments)
        .map(|((a, b), cat)| (a.clone(), b.clone(), cat.clone()))
        .collect();

    let mut rounds: Vec<Round> = Vec::new();
    let mut round_index = 0u32;

    while !pending.is_empty() {
        let mut slot: Vec<(String, String, Option<String>)> = Vec::new();
        let mut used_teams: HashSet<String> = HashSet::new();
        let mut used_tables: HashSet<String> = HashSet::new();
        let mut deferred: Vec<(String, String, Option<String>)> = Vec::new();

        for (a, b, cat) in pending {
            if b == BYE {
                if !used_teams.contains(&a) {
                    used_teams.insert(a.clone());
                    slot.push((a, b, None));
                } else {
                    deferred.push((a, b, cat));
                }
                continue;
            }

            if used_teams.contains(&a) || used_teams.contains(&b) {
                deferred.push((a, b, cat));
                continue;
            }

            let table = match &cat {
                Some(c) => tables.iter().find(|tbl| &tbl.category == c && !used_tables.contains(&tbl.id)),
                None    => tables.iter().find(|tbl| !used_tables.contains(&tbl.id)),
            };

            if let Some(tbl) = table {
                used_teams.insert(a.clone());
                used_teams.insert(b.clone());
                used_tables.insert(tbl.id.clone());
                slot.push((a, b, Some(tbl.id.clone())));
            } else {
                deferred.push((a, b, cat));
            }
        }

        // Safety: force progress if nothing was placed (shouldn't happen with valid input)
        if slot.is_empty() {
            if let Some((a, b, cat)) = deferred.first().cloned() {
                deferred.remove(0);
                let tid = cat.as_deref()
                    .and_then(|c| tables.iter().find(|tbl| tbl.category == c))
                    .map(|tbl| tbl.id.clone());
                slot.push((a, b, tid));
            } else {
                break;
            }
        }

        pending = deferred;

        let matches: Vec<Match> = slot.into_iter().map(|(a, b, tid)| {
            make_match(round_index, &a, &b, if b == BYE { None } else { tid })
        }).collect();

        rounds.push(Round {
            index: round_index,
            generated_at: Utc::now(),
            matches,
        });

        round_index += 1;
    }

    rounds
}

/// How many of a match's teams want to play (early, late).
type Wishes = (i32, i32);

fn wishes(prefs: &HashMap<String, PlayTime>, m: &Match) -> Wishes {
    if m.team_b == BYE { return (0, 0); } // nobody has to be there
    let count = |p| [&m.team_a, &m.team_b].iter().filter(|id| prefs.get(**id) == Some(&p)).count() as i32;
    (count(PlayTime::Early), count(PlayTime::Late))
}

/// How badly playing in `round` misses the wishes. Counted per team, so an early team
/// meeting a late team doesn't cancel out, and squared, so one far-off match is worse
/// than several slightly-off ones.
fn slot_cost((early, late): Wishes, round: usize, n_rounds: usize) -> i32 {
    let from_end = n_rounds - 1 - round;
    early * (round * round) as i32 + late * (from_end * from_end) as i32
}

fn preference_cost(rounds: &[Round], prefs: &HashMap<String, PlayTime>) -> i32 {
    rounds.iter().enumerate()
        .map(|(i, r)| r.matches.iter().map(|m| slot_cost(wishes(prefs, m), i, rounds.len())).sum::<i32>())
        .sum()
}

/// Move early/late teams' matches towards their preferred end, by swapping them with
/// matches in other rounds or moving them to an idle table. Tables are only traded
/// within a category, so round count and category balance stay as they were.
fn apply_preferences(rounds: &mut [Round], tables: &[TableConfig], prefs: &HashMap<String, PlayTime>) {
    let category = |m: &Match| tables.iter().find(|t| Some(&t.id) == m.table_id.as_ref()).map(|t| &t.category);
    let plays = |m: &Match, id: &String| id == &m.team_a || id == &m.team_b;
    // Can `new` join this round (replacing match `skip`) without a team playing twice?
    let fits = |r: &Round, skip: Option<usize>, new: &Match| r.matches.iter().enumerate()
        .all(|(i, m)| Some(i) == skip || !(plays(m, &new.team_a) || plays(m, &new.team_b)));
    let idle_table = |r: &Round, cat: Option<&String>| tables.iter()
        .find(|t| Some(&t.category) == cat && r.matches.iter().all(|m| m.table_id.as_ref() != Some(&t.id)))
        .map(|t| t.id.clone());

    // Byes would block a round the team could play in; they are put back at the end.
    let mut byes: Vec<Match> = Vec::new();
    for r in rounds.iter_mut() {
        let (bye, play) = std::mem::take(&mut r.matches).into_iter().partition(|m| m.team_b == BYE);
        r.matches = play;
        byes.extend::<Vec<Match>>(bye);
    }

    let n = rounds.len();
    // ponytail: greedy steps, may stop short of the optimum; trying many candidates covers that.
    // Terminates because every step strictly lowers preference_cost.
    loop {
        // (gain, from round, match, to round, match to swap with or None for an idle table)
        let mut best: Option<(i32, usize, usize, usize, Option<usize>)> = None;
        {
            let info: Vec<Vec<(Wishes, Option<&String>)>> = rounds.iter()
                .map(|r| r.matches.iter().map(|m| (wishes(prefs, m), category(m))).collect())
                .collect();
            for r1 in 0..n {
                for (i, &(wx, cx)) in info[r1].iter().enumerate() {
                    if wx == (0, 0) { continue; }
                    let x = &rounds[r1].matches[i];
                    for r2 in (0..n).filter(|&r2| r2 != r1) {
                        let gain_x = slot_cost(wx, r1, n) - slot_cost(wx, r2, n);
                        // Never empty a round completely.
                        if info[r1].len() > 1 && gain_x > best.map_or(0, |b| b.0)
                            && fits(&rounds[r2], None, x) && idle_table(&rounds[r2], cx).is_some() {
                            best = Some((gain_x, r1, i, r2, None));
                        }
                        for (j, &(wy, cy)) in info[r2].iter().enumerate() {
                            let gain = gain_x + slot_cost(wy, r2, n) - slot_cost(wy, r1, n);
                            if gain > best.map_or(0, |b| b.0) && cx == cy
                                && fits(&rounds[r2], Some(j), x)
                                && fits(&rounds[r1], Some(i), &rounds[r2].matches[j]) {
                                best = Some((gain, r1, i, r2, Some(j)));
                            }
                        }
                    }
                }
            }
        }
        let Some((_, r1, i, r2, swap_with)) = best else { break };
        let mut x = rounds[r1].matches.remove(i);
        if let Some(j) = swap_with {
            let mut y = rounds[r2].matches.remove(j);
            std::mem::swap(&mut x.table_id, &mut y.table_id);
            rounds[r1].matches.insert(i, y);
            rounds[r2].matches.insert(j, x);
        } else {
            x.table_id = idle_table(&rounds[r2], category(&x));
            rounds[r2].matches.push(x);
        }
    }

    for bye in byes {
        // A team with a bye always has a free round: the bye had one to itself before.
        // Prefer a round that only held the bye, so that no round ends up empty.
        let free = rounds.iter().position(|r| r.matches.is_empty())
            .or_else(|| rounds.iter().position(|r| fits(r, None, &bye)))
            .expect("a free round for the bye");
        rounds[free].matches.push(bye);
    }
    for (i, r) in rounds.iter_mut().enumerate() {
        for m in &mut r.matches { m.round_index = i as i32; }
    }
}

/// Generate the complete group-phase schedule.
///
/// Every team gets exactly `swiss_rounds` games. Category balance is tried from strict
/// to loose: same category mix for every team, then the proportional share rounded
/// either way, then one game more off (e.g. 7 teams with 2 games on 1:1 tables can't
/// all play 1+1). Only if none of that works is the game count raised, by at most
/// `max_round_extension`. Per step, `schedule_attempts` seeded candidates are generated
/// and the one needing the fewest scheduling rounds wins; ties go to the one that best
/// fits the teams' early/late preferences.
pub fn generate_full_schedule(t: &mut Tournament) {
    let team_ids: Vec<String> = t.teams.iter().map(|tm| tm.id.clone()).collect();
    let tables = &t.config.tables;
    let mut rng = ChaCha8Rng::seed_from_u64(t.config.random_seed);
    let prefs: HashMap<String, PlayTime> = t.teams.iter()
        .filter(|tm| tm.play_time != PlayTime::Normal)
        .map(|tm| (tm.id.clone(), tm.play_time))
        .collect();
    // Pick the bye team up front: a bye is a free win, and comparing candidates would
    // otherwise favour those where a late team has one match less to place.
    let bye_team = if prefs.is_empty() { None } else { team_ids.choose(&mut rng) };
    let batch = |pairs: &[(String, String)], cats: &[Option<String>]| {
        let mut rounds = batch_into_rounds(pairs, cats, tables);
        if !prefs.is_empty() { apply_preferences(&mut rounds, tables, &prefs); }
        rounds
    };
    // Preferences are harder to satisfy, so look at more candidates.
    let attempts = t.config.schedule_attempts.max(1).saturating_mul(if prefs.is_empty() { 1 } else { 10 });
    let score = |rounds: &[Round]| (rounds.len(), preference_cost(rounds, &prefs));
    let mut best: Option<Vec<Round>> = None;

    'search: for extra in 0..=t.config.max_round_extension {
        for slack in [None, Some(0), Some(1)] {
            for _ in 0..attempts {
                let pairs = generate_pairings(&team_ids, t.config.swiss_rounds + extra, bye_team, &mut rng);
                let Some(cats) = try_assign_categories(&pairs, tables, slack, &mut rng) else { continue };
                let rounds = batch(&pairs, &cats);
                if best.as_ref().is_none_or(|b| score(&rounds) < score(b)) {
                    best = Some(rounds);
                }
                // Every table busy in every round and all preferences met: can't do better.
                let games = pairs.iter().filter(|(_, b)| b != BYE).count();
                if best.as_ref().is_some_and(|b| score(b) <= (games.div_ceil(tables.len().max(1)), 0)) {
                    break 'search;
                }
            }
            if best.is_some() { break 'search; }
        }
    }

    // Last resort: right number of games, categories ignored.
    t.rounds = best.unwrap_or_else(|| {
        let pairs = generate_pairings(&team_ids, t.config.swiss_rounds, bye_team, &mut rng);
        batch(&pairs, &vec![None; pairs.len()])
    });
    t.phase = Phase::Group;
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::model::*;
    use chrono::Utc;

    fn make_tournament(n: usize, seed: u64, n_tables: usize, matches_per_team: u32) -> Tournament {
        let teams: Vec<Team> = (0..n)
            .map(|i| Team { id: format!("T{i}"), name: format!("Team{i}"), play_time: PlayTime::Normal })
            .collect();
        let tables: Vec<TableConfig> = (0..n_tables)
            .map(|i| TableConfig {
                id: format!("tbl{i}"),
                name: format!("Table {i}"),
                category: if i < n_tables / 2 { "indoor" } else { "outdoor" }.into(),
            })
            .collect();
        Tournament {
            schema_version: 1,
            id: "t".into(),
            name: "T".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            config: TournamentConfig {
                format: FormatKind::Swiss,
                tables,
                swiss_rounds: matches_per_team,
                playoff_team_count: 4,
                allow_byes: true,
                random_seed: seed,
                default_match_minutes: 0,
                max_round_extension: 3,
                schedule_attempts: 10,
            },
            teams,
            phase: Phase::Setup,
            rounds: vec![],
            playoffs: None,
        }
    }

    #[test]
    fn schedule_is_deterministic() {
        let mut t1 = make_tournament(8, 42, 2, 4);
        let mut t2 = make_tournament(8, 42, 2, 4);
        generate_full_schedule(&mut t1);
        generate_full_schedule(&mut t2);
        assert_eq!(t1.rounds.len(), t2.rounds.len());
        let pairs1: Vec<_> = t1.rounds.iter().flat_map(|r| r.matches.iter().map(|m| (m.team_a.clone(), m.team_b.clone()))).collect();
        let pairs2: Vec<_> = t2.rounds.iter().flat_map(|r| r.matches.iter().map(|m| (m.team_a.clone(), m.team_b.clone()))).collect();
        assert_eq!(pairs1, pairs2);
    }

    #[test]
    fn no_team_appears_twice_in_same_round() {
        let mut t = make_tournament(28, 42, 6, 3);
        generate_full_schedule(&mut t);
        for round in &t.rounds {
            let mut seen = HashSet::new();
            for m in &round.matches {
                assert!(seen.insert(m.team_a.clone()), "duplicate {} in round {}", m.team_a, round.index);
                if m.team_b != BYE {
                    assert!(seen.insert(m.team_b.clone()), "duplicate {} in round {}", m.team_b, round.index);
                }
            }
        }
    }

    #[test]
    fn each_round_has_at_most_n_tables_matches() {
        let n_tables = 6;
        let mut t = make_tournament(28, 0, n_tables, 3);
        generate_full_schedule(&mut t);
        for round in &t.rounds {
            let playable = round.matches.iter().filter(|m| m.team_b != BYE).count();
            assert!(playable <= n_tables, "round {} has {} matches > {} tables", round.index, playable, n_tables);
        }
    }

    #[test]
    fn each_team_plays_at_least_configured_games() {
        let matches_per_team = 3u32;
        let max_ext = 3u32;
        let mut t = make_tournament(28, 1, 6, matches_per_team);
        t.config.max_round_extension = max_ext;
        generate_full_schedule(&mut t);

        for team in &t.teams.clone() {
            let played = t.rounds.iter()
                .flat_map(|r| r.matches.iter())
                .filter(|m| m.team_b != BYE && (m.team_a == team.id || m.team_b == team.id))
                .count() as u32;
            assert!(
                played >= matches_per_team,
                "Team {} played {played} < {matches_per_team}", team.id
            );
            assert!(
                played <= matches_per_team + max_ext,
                "Team {} played {played} > {} (configured + extension)", team.id, matches_per_team + max_ext
            );
        }
    }

    #[test]
    fn odd_team_count_with_even_games_needs_no_byes() {
        let mut t = make_tournament(7, 0, 2, 4);
        generate_full_schedule(&mut t);
        let bye_count = t.rounds.iter()
            .flat_map(|r| r.matches.iter())
            .filter(|m| m.status == MatchStatus::Bye)
            .count();
        // 7 × 4 games split evenly into pairs → nobody needs a bye
        assert_eq!(bye_count, 0);
    }

    #[test]
    fn phase_changes_to_group() {
        let mut t = make_tournament(4, 1, 2, 2);
        assert_eq!(t.phase, Phase::Setup);
        generate_full_schedule(&mut t);
        assert_eq!(t.phase, Phase::Group);
    }

    /// Every team should play the same number of games in each category.
    ///
    /// The solver may extend swiss_rounds by up to max_round_extension to achieve
    /// an integer target. For cases where extension makes targets exact integers,
    /// we require max - min == 0 (perfect balance).
    #[test]
    fn category_balance_exact_for_integer_targets() {
        // Cases where an even mpt (or extension) yields integer per-cat targets
        // Tables: n_tables/2 indoor + n_tables/2 outdoor
        let cases: &[(usize, usize, u32)] = &[
            (16, 4, 4),  // target = 2 indoor, 2 outdoor (exact with mpt=4)
            (10, 6, 4),  // target = 2, 2 (exact)
            (8,  4, 4),  // target = 2, 2 (exact)
            (28, 6, 4),  // target = 2, 2 (exact)
        ];

        for &(n_teams, n_tables, mpt) in cases {
            let mut t = make_tournament(n_teams, 77, n_tables, mpt);
            t.config.max_round_extension = 0; // no extension needed when target already exact
            generate_full_schedule(&mut t);

            for team in &t.teams.clone() {
                let mut counts: HashMap<String, u32> = HashMap::new();
                for round in &t.rounds {
                    for m in &round.matches {
                        let is_participant = m.team_a == team.id || m.team_b == team.id;
                        if !is_participant || m.team_b == BYE { continue; }
                        if let Some(ref tid) = m.table_id {
                            let cat = t.config.tables.iter()
                                .find(|tbl| &tbl.id == tid)
                                .map(|tbl| tbl.category.as_str())
                                .unwrap_or("unknown");
                            *counts.entry(cat.to_string()).or_insert(0) += 1;
                        }
                    }
                }

                if counts.len() > 1 {
                    let min_val = *counts.values().min().unwrap();
                    let max_val = *counts.values().max().unwrap();
                    assert_eq!(
                        max_val, min_val,
                        "Team {} (n_teams={n_teams}, n_tables={n_tables}, mpt={mpt}): \
                         category imbalance {counts:?}",
                        team.id
                    );
                }
            }
        }
    }

    /// For odd mpt with equal categories the solver extends by 1 round to reach
    /// an even (integer) target. Every team's cat counts should then be exact.
    #[test]
    fn category_balance_after_extension() {
        let cases: &[(usize, usize, u32)] = &[
            (28, 6, 3),  // 3 games, equal cats → extend to 4
            (8,  2, 3),  // 3 games, equal cats → extend to 4
        ];

        for &(n_teams, n_tables, mpt) in cases {
            let mut t = make_tournament(n_teams, 77, n_tables, mpt);
            t.config.max_round_extension = 3;
            generate_full_schedule(&mut t);

            // After extension, every non-bye team should have equal cat counts
            for team in &t.teams.clone() {
                let mut counts: HashMap<String, u32> = HashMap::new();
                for round in &t.rounds {
                    for m in &round.matches {
                        let is_participant = m.team_a == team.id || m.team_b == team.id;
                        if !is_participant || m.team_b == BYE { continue; }
                        if let Some(ref tid) = m.table_id {
                            let cat = t.config.tables.iter()
                                .find(|tbl| &tbl.id == tid)
                                .map(|tbl| tbl.category.as_str())
                                .unwrap_or("unknown");
                            *counts.entry(cat.to_string()).or_insert(0) += 1;
                        }
                    }
                }

                if counts.len() > 1 {
                    let total: u32 = counts.values().sum();
                    // Only teams that actually played an even number of games can be exactly balanced
                    if total % 2 == 0 {
                        let min_val = *counts.values().min().unwrap();
                        let max_val = *counts.values().max().unwrap();
                        assert_eq!(
                            max_val, min_val,
                            "Team {} (n_teams={n_teams}, n_tables={n_tables}, mpt={mpt}, total={total}): \
                             category imbalance {counts:?}",
                            team.id
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn single_category_always_balanced() {
        // All tables in one category → every match in that category, trivially balanced
        let n = 10usize;
        let mut t = Tournament {
            schema_version: 1,
            id: "t".into(),
            name: "T".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            config: TournamentConfig {
                format: FormatKind::Swiss,
                tables: (0..4).map(|i| TableConfig { id: format!("t{i}"), name: format!("T{i}"), category: "indoor".into() }).collect(),
                swiss_rounds: 3,
                playoff_team_count: 4,
                allow_byes: true,
                random_seed: 5,
                default_match_minutes: 0,
                max_round_extension: 3,
                schedule_attempts: 10,
            },
            teams: (0..n).map(|i| Team { id: format!("T{i}"), name: format!("Team{i}"), play_time: PlayTime::Normal }).collect(),
            phase: Phase::Setup,
            rounds: vec![],
            playoffs: None,
        };
        generate_full_schedule(&mut t);
        for round in &t.rounds {
            for m in &round.matches {
                if m.team_b != BYE {
                    assert!(m.table_id.is_some(), "match without table");
                    let cat = t.config.tables.iter().find(|tbl| Some(&tbl.id) == m.table_id.as_ref()).map(|tbl| tbl.category.as_str()).unwrap_or("");
                    assert_eq!(cat, "indoor");
                }
            }
        }
    }

    #[test]
    fn calculate_category_targets_sums_to_total() {
        let tables: Vec<TableConfig> = vec![
            TableConfig { id: "1".into(), name: "A".into(), category: "indoor".into() },
            TableConfig { id: "2".into(), name: "B".into(), category: "indoor".into() },
            TableConfig { id: "3".into(), name: "C".into(), category: "outdoor".into() },
        ];
        for total in 0u32..10 {
            let targets = calculate_category_targets(total, &tables);
            let sum: u32 = targets.values().sum();
            assert_eq!(sum, total, "targets sum {sum} != {total} for {tables:?}");
        }
    }

    #[test]
    fn late_and_early_teams_play_at_their_end() {
        for seed in 0..5 {
            let mut plain = make_tournament(25, seed, 6, 4);
            let mut t = plain.clone();
            t.teams[3].play_time = PlayTime::Late;
            t.teams[17].play_time = PlayTime::Late;
            t.teams[8].play_time = PlayTime::Early;
            generate_full_schedule(&mut plain);
            generate_full_schedule(&mut t);

            let rounds_of = |id: &str| -> Vec<usize> {
                t.rounds.iter().enumerate()
                    .filter(|(_, r)| r.matches.iter().any(|m| m.team_a == id || m.team_b == id))
                    .map(|(i, _)| i).collect()
            };
            assert_eq!(t.rounds.len(), plain.rounds.len(), "seed {seed}");
            for id in ["T3", "T17"] {
                assert_eq!(rounds_of(id), [5, 6, 7, 8], "seed {seed}: {id}");
            }
            assert_eq!(rounds_of("T8"), [0, 1, 2, 3], "seed {seed}");
            for (i, r) in t.rounds.iter().enumerate() {
                assert_eq!(r.index as usize, i);
                let mut seen = HashSet::new();
                let mut used = HashSet::new();
                for m in &r.matches {
                    assert_eq!(m.round_index as usize, i);
                    assert!(seen.insert(&m.team_a) && seen.insert(&m.team_b));
                    assert!(used.insert(m.table_id.as_ref().unwrap()));
                }
            }
        }
    }

    /// Few tables and an odd number of games: needs idle tables, and has a bye.
    #[test]
    fn preferences_use_idle_tables_and_do_not_attract_the_bye() {
        let mut t = make_tournament(30, 1, 2, 3);
        t.teams[0].play_time = PlayTime::Late;
        generate_full_schedule(&mut t);
        let first = t.rounds.iter().position(|r| r.matches.iter().any(|m| m.team_a == "T0" || m.team_b == "T0"));
        assert!(first.unwrap() + 4 >= t.rounds.len(), "first match in round index {first:?} of {}", t.rounds.len());

        let mut byes = 0;
        for seed in 0..40 {
            let mut t = make_tournament(15, seed, 6, 3);
            t.teams[0].play_time = PlayTime::Late;
            generate_full_schedule(&mut t);
            byes += t.rounds.iter().flat_map(|r| &r.matches).filter(|m| m.team_b == BYE && m.team_a == "T0").count();
            for (i, r) in t.rounds.iter().enumerate() {
                let mut seen = HashSet::new();
                let mut used = HashSet::new();
                assert!(!r.matches.is_empty());
                for m in &r.matches {
                    assert_eq!(m.round_index as usize, i);
                    assert!(seen.insert(&m.team_a) && (m.team_b == BYE || seen.insert(&m.team_b)));
                    assert!(m.team_b == BYE || used.insert(m.table_id.as_ref().unwrap()));
                }
            }
        }
        assert!(byes <= 10, "late team got {byes} of 40 byes, fair share is under 3");
    }

    #[test]
    fn teams_saved_without_play_time_still_load() {
        let team: Team = serde_json::from_str(r#"{"id":"a","name":"A"}"#).unwrap();
        assert_eq!(team.play_time, PlayTime::Normal);
    }

    #[test]
    fn exact_game_count_and_no_avoidable_rematches() {
        for n in 2..=20usize {
            for games in 1..=6u32 {
                for seed in 0..5 {
                    // Alternate 3:3 and 5:1 indoor/outdoor tables
                    let mut t = make_tournament(n, seed, 6, games);
                    if seed % 2 == 1 {
                        for tbl in &mut t.config.tables[3..5] { tbl.category = "indoor".into(); }
                    }
                    generate_full_schedule(&mut t);
                    let label = format!("n={n} games={games} seed={seed}");

                    let mut results: HashMap<&str, u32> = HashMap::new();
                    let mut met: HashMap<(&str, &str), u32> = HashMap::new();
                    let mut byes = 0;
                    for round in &t.rounds {
                        let mut tables = HashSet::new();
                        for m in &round.matches {
                            let (a, b) = (m.team_a.as_str(), m.team_b.as_str());
                            assert_ne!(a, b, "{label}");
                            *results.entry(a).or_default() += 1;
                            if b == BYE { byes += 1; continue; }
                            *results.entry(b).or_default() += 1;
                            *met.entry((a.min(b), a.max(b))).or_default() += 1;
                            assert!(tables.insert(m.table_id.clone().expect("table")), "table reused, {label}");
                        }
                    }
                    assert_eq!(results.len(), n, "{label}");
                    assert!(results.values().all(|&c| c == games), "{label}: {results:?}");
                    assert_eq!(byes, (n as u32 * games) % 2, "{label}");
                    let max_meetings = games.div_ceil(n as u32 - 1);
                    assert!(met.values().all(|&c| c <= max_meetings), "rematch, {label}");
                }
            }
        }
    }
}
